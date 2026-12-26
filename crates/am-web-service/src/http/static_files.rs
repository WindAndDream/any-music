use std::path::Path;

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use tower_http::services::{ServeDir, ServeFile};

use crate::error::ServiceError;

#[derive(Clone)]
struct LocalAuthorities {
    ipv4: HeaderValue,
    localhost: HeaderValue,
}

impl LocalAuthorities {
    fn for_port(port: u16) -> Self {
        Self {
            ipv4: HeaderValue::from_str(&format!("127.0.0.1:{port}"))
                .expect("the loopback socket is a valid Host header"),
            localhost: HeaderValue::from_str(&format!("localhost:{port}"))
                .expect("localhost is a valid Host header"),
        }
    }
}

pub(crate) fn wrap_local_host_guard(router: Router, port: u16) -> Router {
    let authorities = LocalAuthorities::for_port(port);
    router.layer(middleware::from_fn_with_state(authorities, local_request))
}

pub(crate) fn attach_local_static_routes(api_router: Router, port: u16, dist: &Path) -> Router {
    let router = api_router
        .route("/", get(|| async { Redirect::temporary("/index.html") }))
        .route_service("/index.html", ServeFile::new(dist.join("index.html")))
        .nest_service(
            "/assets",
            ServeDir::new(dist.join("assets")).append_index_html_on_directories(false),
        );
    wrap_local_host_guard(router, port)
}

async fn local_request(
    State(authorities): State<LocalAuthorities>,
    request: Request,
    next: Next,
) -> Response {
    let host = request.headers().get(header::HOST);
    if host != Some(&authorities.ipv4) && host != Some(&authorities.localhost) {
        return ServiceError::Forbidden.into_response();
    }
    let is_html = matches!(
        request.uri().path(),
        "/" | "/index.html" | "/setup/userscript"
    );
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    if is_html {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}
