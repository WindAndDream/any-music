use std::collections::HashMap;

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, get_current_timestamp};
use serde::Deserialize;
use url::Url;
use uuid::Uuid;

use crate::error::ServiceError;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub(crate) enum Permission {
    #[serde(rename = "playlists:read")]
    Read,
    #[serde(rename = "playlists:create")]
    Create,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Binding {
    subject: String,
    local_user_id: String,
    permissions: Vec<Permission>,
}

#[derive(Clone)]
pub(crate) struct Actor {
    pub(crate) local_user_id: String,
    permissions: Vec<Permission>,
}

impl Actor {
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

#[derive(Deserialize)]
struct AccessClaims {
    sub: String,
    iat: u64,
    exp: u64,
}

pub struct IdentityResolver {
    key: DecodingKey,
    validation: Validation,
    bindings: HashMap<String, Actor>,
}

impl IdentityResolver {
    pub fn new(
        issuer: &str,
        audience: &str,
        public_key: &[u8],
        bindings: &[u8],
    ) -> Result<Self, &'static str> {
        let url = Url::parse(issuer).map_err(|_| "Configure an HTTPS token issuer.")?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.query().is_some()
        {
            return Err("Configure an HTTPS token issuer.");
        }
        if audience.trim().is_empty() {
            return Err("Configure a dedicated token audience.");
        }
        if !public_key
            .trim_ascii_start()
            .starts_with(b"-----BEGIN PUBLIC KEY-----")
        {
            return Err("Configure an RSA public key in SPKI PEM format.");
        }
        let key = DecodingKey::from_rsa_pem(public_key)
            .map_err(|_| "Configure an RSA public key in SPKI PEM format.")?;
        let configured: Vec<Binding> =
            serde_json::from_slice(bindings).map_err(|_| "Invalid subject bindings.")?;
        if configured.is_empty() {
            return Err("Configure at least one external subject binding.");
        }
        let mut bindings = HashMap::new();
        for binding in configured {
            let valid_id = binding
                .local_user_id
                .strip_prefix("local-user:")
                .is_some_and(|value| {
                    Uuid::parse_str(value).is_ok_and(|id| id.hyphenated().to_string() == value)
                });
            if binding.subject.trim().is_empty()
                || binding.subject.encode_utf16().count() > 255
                || !valid_id
                || binding.permissions.is_empty()
                || bindings.contains_key(&binding.subject)
            {
                return Err("Invalid or duplicate subject binding.");
            }
            bindings.insert(
                binding.subject,
                Actor {
                    local_user_id: binding.local_user_id,
                    permissions: binding.permissions,
                },
            );
        }

        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = 0;
        validation.validate_nbf = true;
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["iss", "aud", "sub", "exp"]);
        Ok(Self {
            key,
            validation,
            bindings,
        })
    }

    pub(crate) fn authenticate(&self, authorization: Option<&str>) -> Result<Actor, ServiceError> {
        let token = authorization
            .filter(|header| header.len() <= 8192)
            .and_then(|header| header.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
            .map(|(_, token)| token)
            .ok_or(ServiceError::Unauthenticated)?;
        let data = decode::<AccessClaims>(token, &self.key, &self.validation)
            .map_err(|_| ServiceError::Unauthenticated)?;
        let now = get_current_timestamp();
        let typ = data.header.typ.as_deref().unwrap_or_default();
        if !(typ.eq_ignore_ascii_case("at+jwt") || typ.eq_ignore_ascii_case("application/at+jwt"))
            || data.claims.iat > now
            || now - data.claims.iat > 600
            || data.claims.exp <= now
        {
            return Err(ServiceError::Unauthenticated);
        }
        self.bindings
            .get(&data.claims.sub)
            .cloned()
            .ok_or(ServiceError::Forbidden)
    }
}
