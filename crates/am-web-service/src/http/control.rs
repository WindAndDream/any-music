use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::{error::ServiceError, http::response_headers};

pub const STOP_TOKEN_HEADER: &str = "x-any-music-stop-token";

#[derive(Clone)]
pub struct LocalControl {
    inner: Arc<LocalControlInner>,
}

struct LocalControlInner {
    instance_id: String,
    pid: u32,
    stop_token: String,
    serves_web: bool,
    serves_userscript: bool,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
}

impl std::fmt::Debug for LocalControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalControl")
            .field("instance_id", &self.inner.instance_id)
            .field("pid", &self.inner.pid)
            .field("stop_token", &"[redacted]")
            .field("serves_web", &self.inner.serves_web)
            .field("serves_userscript", &self.inner.serves_userscript)
            .finish()
    }
}

impl LocalControl {
    pub fn new(serves_web: bool, serves_userscript: bool) -> (Self, oneshot::Receiver<()>) {
        let mut token_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut token_bytes);
        let stop_token = URL_SAFE_NO_PAD.encode(token_bytes);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let control = Self {
            inner: Arc::new(LocalControlInner {
                instance_id: Uuid::new_v4().to_string(),
                pid: std::process::id(),
                stop_token,
                serves_web,
                serves_userscript,
                shutdown_tx: Mutex::new(Some(shutdown_tx)),
            }),
        };
        (control, shutdown_rx)
    }

    pub fn instance_id(&self) -> &str {
        &self.inner.instance_id
    }

    pub fn pid(&self) -> u32 {
        self.inner.pid
    }

    pub fn stop_token(&self) -> &str {
        &self.inner.stop_token
    }

    pub fn serves_web(&self) -> bool {
        self.inner.serves_web
    }

    pub fn serves_userscript(&self) -> bool {
        self.inner.serves_userscript
    }

    fn verify_request(&self, headers: &HeaderMap) -> Result<(), ServiceError> {
        // Control routes are strictly for local CLI processes, never browser pages.
        if headers.contains_key(header::ORIGIN) || headers.contains_key("sec-fetch-site") {
            return Err(ServiceError::Forbidden);
        }
        let provided = headers
            .get(STOP_TOKEN_HEADER)
            .and_then(|value| value.to_str().ok())
            .ok_or(ServiceError::Forbidden)?;
        if !constant_time_eq(provided.as_bytes(), self.inner.stop_token.as_bytes()) {
            return Err(ServiceError::Forbidden);
        }
        Ok(())
    }

    fn trigger_shutdown(&self) {
        let sender = self
            .inner
            .shutdown_tx
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some(tx) = sender {
            let _ = tx.send(());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalStatusPayload {
    pub status: String,
    pub pid: u32,
    pub instance_id: String,
    pub serves_web: bool,
    pub serves_userscript: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct LocalShutdownPayload {
    status: &'static str,
    instance_id: String,
}

pub(crate) fn attach_local_control_routes(
    router: Router,
    local_control: Option<LocalControl>,
) -> Router {
    let Some(control) = local_control else {
        return router;
    };
    let control_routes = Router::new()
        .route(
            "/_local/status",
            get(get_local_status).fallback(|| async { ServiceError::MethodNotAllowed("GET") }),
        )
        .route(
            "/_local/shutdown",
            post(post_local_shutdown).fallback(|| async { ServiceError::MethodNotAllowed("POST") }),
        )
        .with_state(control)
        .layer(middleware::from_fn(response_headers));
    router.merge(control_routes)
}

async fn get_local_status(
    State(control): State<LocalControl>,
    headers: HeaderMap,
) -> Result<Response, ServiceError> {
    control.verify_request(&headers)?;
    Ok((
        StatusCode::OK,
        Json(LocalStatusPayload {
            status: "ok".into(),
            pid: control.pid(),
            instance_id: control.instance_id().to_owned(),
            serves_web: control.serves_web(),
            serves_userscript: control.serves_userscript(),
        }),
    )
        .into_response())
}

async fn post_local_shutdown(
    State(control): State<LocalControl>,
    headers: HeaderMap,
) -> Result<Response, ServiceError> {
    control.verify_request(&headers)?;
    control.trigger_shutdown();
    Ok((
        StatusCode::OK,
        Json(LocalShutdownPayload {
            status: "stopping",
            instance_id: control.instance_id().to_owned(),
        }),
    )
        .into_response())
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}
