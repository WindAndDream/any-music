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

pub(crate) fn attach_local_static_routes(api_router: Router, port: u16, dist: &Path) -> Router {
    let authority = HeaderValue::from_str(&format!("127.0.0.1:{port}"))
        .expect("the loopback socket is a valid Host header");
    api_router
        .route("/", get(|| async { Redirect::temporary("/index.html") }))
        .route_service("/index.html", ServeFile::new(dist.join("index.html")))
        .route_service(
            "/local-playlists.html",
            ServeFile::new(dist.join("remote.html")),
        )
        .route_service("/remote.html", ServeFile::new(dist.join("remote.html")))
        .nest_service(
            "/assets",
            ServeDir::new(dist.join("assets")).append_index_html_on_directories(false),
        )
        .layer(middleware::from_fn_with_state(authority, local_request))
}

async fn local_request(
    State(authority): State<HeaderValue>,
    request: Request,
    next: Next,
) -> Response {
    if request.headers().get(header::HOST) != Some(&authority) {
        return ServiceError::Forbidden.into_response();
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}
