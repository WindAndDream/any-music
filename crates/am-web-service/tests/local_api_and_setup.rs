use std::{fs, net::Ipv4Addr, sync::OnceLock, time::Duration};

use am_web_service::{
    IdentityResolver, ServiceRuntimeOptions, SqliteStore, local_api_router,
    local_api_router_with_options, local_workbench_router_with_options,
    playlist_router_with_options,
};
use axum::Router;
use pkcs8::{EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode, header, redirect::Policy};
use rsa::{Generate, PrivateKey};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};

const SAMPLE_USERSCRIPT: &str = r#"// ==UserScript==
// @name         Any Music
// @namespace    https://github.com/any-music
// @version      0.3.2
// @match        *://*/*
// ==/UserScript==
console.log("synthetic-any-music-userscript");
"#;

struct RunningServer {
    port: u16,
    origin: String,
    client: Client,
    shutdown_tx: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl RunningServer {
    async fn start(build_router: impl FnOnce(u16) -> Router) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let origin = format!("http://127.0.0.1:{port}");
        let app = build_router(port);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
                .unwrap();
        });
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(Policy::none())
            .build()
            .unwrap();
        Self {
            port,
            origin,
            client,
            shutdown_tx: Some(shutdown_tx),
            handle,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }

    async fn stop(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        self.handle.await.unwrap();
    }
}

fn remote_identity() -> IdentityResolver {
    static PUBLIC_PEM: OnceLock<String> = OnceLock::new();
    let public_pem = PUBLIC_PEM.get_or_init(|| {
        PrivateKey::generate()
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap()
    });
    let bindings = json!([{
        "subject": "alice",
        "localUserId": "local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee",
        "permissions": ["library:read"]
    }]);
    IdentityResolver::new(
        "https://identity.example.test",
        "any-music-web",
        public_pem.as_bytes(),
        &bindings.to_string().into_bytes(),
    )
    .unwrap()
}

#[tokio::test]
async fn local_api_router_serves_api_without_web_dist_and_enforces_host_and_client_guards() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("local-api.sqlite3");
    let server =
        RunningServer::start(|port| local_api_router(port, SqliteStore::open(&db).unwrap())).await;

    // Health endpoint succeeds without static dist and reports local-service mode.
    let health = server
        .client
        .get(server.url("/api/v1/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    assert_eq!(
        health.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert_eq!(
        health
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    assert_eq!(
        health.headers().get(header::X_FRAME_OPTIONS).unwrap(),
        "DENY"
    );
    let health_json: Value = health.json().await.unwrap();
    assert_eq!(health_json["status"], "ok");
    assert_eq!(health_json["mode"], "local-service");

    // Static web workbench paths and unconfigured setup routes return structured 404.
    for path in [
        "/",
        "/index.html",
        "/setup/userscript",
        "/setup/any-music.user.js",
    ] {
        let res = server.client.get(server.url(path)).send().await.unwrap();
        assert_eq!(
            res.status(),
            StatusCode::NOT_FOUND,
            "path {path} should 404"
        );
        let body: Value = res.json().await.unwrap();
        assert_eq!(body["error"]["code"], "not-found");
    }

    // Mismatched Host header is rejected to defend against DNS rebinding.
    let bad_host = server
        .client
        .get(server.url("/api/v1/health"))
        .header(header::HOST, format!("evil.example:{}", server.port))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

    // localhost:<port> Host header is accepted.
    let localhost_health = server
        .client
        .get(server.url("/api/v1/health"))
        .header(header::HOST, format!("localhost:{}", server.port))
        .send()
        .await
        .unwrap();
    assert_eq!(localhost_health.status(), StatusCode::OK);

    // Tauri client CORS preflight and authenticated API access work.
    let preflight = server
        .client
        .request(reqwest::Method::OPTIONS, server.url("/api/v1/library"))
        .header(header::ORIGIN, "http://tauri.localhost")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        preflight
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://tauri.localhost"
    );

    let tauri_lib = server
        .client
        .get(server.url("/api/v1/library"))
        .header(header::ORIGIN, "http://tauri.localhost")
        .header("x-any-music-client", "tauri")
        .send()
        .await
        .unwrap();
    assert_eq!(tauri_lib.status(), StatusCode::OK);
    assert_eq!(
        tauri_lib
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://tauri.localhost"
    );

    // Userscript GM client (no browser Origin) is trusted.
    let userscript_lib = server
        .client
        .get(server.url("/api/v1/library"))
        .header("x-any-music-client", "userscript")
        .send()
        .await
        .unwrap();
    assert_eq!(userscript_lib.status(), StatusCode::OK);

    // Cross-site browser requests are rejected.
    let cross_site = server
        .client
        .get(server.url("/api/v1/library"))
        .header(header::ORIGIN, "https://untrusted.example")
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);
    assert!(
        cross_site
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );

    server.stop().await;
}

#[tokio::test]
async fn local_api_router_serves_userscript_setup_page_and_bundle_when_configured() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("setup.sqlite3");
    let script_path = dir.path().join("any-music.user.js");
    fs::write(&script_path, SAMPLE_USERSCRIPT).unwrap();

    let script_for_router = script_path.clone();
    let server = RunningServer::start(|port| {
        local_api_router_with_options(
            port,
            SqliteStore::open(&db).unwrap(),
            ServiceRuntimeOptions {
                userscript_path: Some(script_for_router),
                ..Default::default()
            },
        )
    })
    .await;

    // GET /setup/userscript serves the offline HTML setup guide even with Sec-Fetch-Site: none.
    let page = server
        .client
        .get(server.url("/setup/userscript"))
        .header("sec-fetch-site", "none")
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(
        page.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert_eq!(
        page.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert_eq!(
        page.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert_eq!(page.headers().get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
    let html = page.text().await.unwrap();
    assert!(html.contains("/setup/any-music.user.js"));
    assert!(html.contains("==UserScript=="));
    assert!(html.contains("chromewebstore.google.com/detail/tampermonkey/"));
    assert!(html.contains("microsoftedge.microsoft.com/addons/detail/tampermonkey/"));
    assert!(html.contains("addons.mozilla.org/firefox/addon/tampermonkey/"));
    assert!(html.contains("https://www.tampermonkey.net/"));
    // Never leak host filesystem paths into the rendered setup page.
    assert!(!html.contains(&script_path.to_string_lossy().to_string()));

    // GET /setup/any-music.user.js serves the exact bundled script as text/javascript without CORS.
    let script_res = server
        .client
        .get(server.url("/setup/any-music.user.js"))
        .header(header::ORIGIN, "http://tauri.localhost")
        .header("sec-fetch-site", "none")
        .send()
        .await
        .unwrap();
    assert_eq!(script_res.status(), StatusCode::OK);
    assert_eq!(
        script_res.headers().get(header::CONTENT_TYPE).unwrap(),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        script_res.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert_eq!(
        script_res
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    assert_eq!(
        script_res.headers().get(header::X_FRAME_OPTIONS).unwrap(),
        "DENY"
    );
    assert!(
        script_res
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
    assert_eq!(script_res.text().await.unwrap(), SAMPLE_USERSCRIPT);

    // Non-GET methods return 405 with route-accurate Allow header.
    for path in ["/setup/userscript", "/setup/any-music.user.js"] {
        let method_err = server.client.post(server.url(path)).send().await.unwrap();
        assert_eq!(method_err.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(method_err.headers().get(header::ALLOW).unwrap(), "GET");
        assert_eq!(
            method_err.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store"
        );
    }

    // Invalid Host header is rejected on setup routes too.
    for path in ["/setup/userscript", "/setup/any-music.user.js"] {
        let bad_host = server
            .client
            .get(server.url(path))
            .header(header::HOST, format!("evil.example:{}", server.port))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);
    }

    // If the userscript file is removed on disk, /setup/any-music.user.js returns structured 404.
    fs::remove_file(&script_path).unwrap();
    let missing = server
        .client
        .get(server.url("/setup/any-music.user.js"))
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let missing_json: Value = missing.json().await.unwrap();
    assert_eq!(missing_json["error"]["code"], "not-found");

    server.stop().await;
}

#[tokio::test]
async fn local_workbench_router_combines_web_dist_and_userscript_setup_while_remote_hides_setup() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("workbench-setup.sqlite3");
    let dist = dir.path().join("dist");
    fs::create_dir_all(dist.join("assets")).unwrap();
    fs::write(dist.join("index.html"), "<!doctype html><title>Web</title>").unwrap();
    let script_path = dir.path().join("any-music.user.js");
    fs::write(&script_path, SAMPLE_USERSCRIPT).unwrap();

    let dist_for_router = dist.clone();
    let script_for_router = script_path.clone();
    let local = RunningServer::start(|port| {
        local_workbench_router_with_options(
            port,
            &dist_for_router,
            SqliteStore::open(&db).unwrap(),
            ServiceRuntimeOptions {
                userscript_path: Some(script_for_router),
                ..Default::default()
            },
        )
    })
    .await;

    let root = local.client.get(local.url("/")).send().await.unwrap();
    assert_eq!(root.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(root.headers().get(header::LOCATION).unwrap(), "/index.html");

    let index = local
        .client
        .get(local.url("/index.html"))
        .send()
        .await
        .unwrap();
    assert_eq!(index.status(), StatusCode::OK);
    assert!(index.text().await.unwrap().contains("<title>Web</title>"));

    let setup_page = local
        .client
        .get(local.url("/setup/userscript"))
        .send()
        .await
        .unwrap();
    assert_eq!(setup_page.status(), StatusCode::OK);

    let setup_js = local
        .client
        .get(local.url("/setup/any-music.user.js"))
        .send()
        .await
        .unwrap();
    assert_eq!(setup_js.status(), StatusCode::OK);
    assert_eq!(setup_js.text().await.unwrap(), SAMPLE_USERSCRIPT);

    local.stop().await;

    // Remote playlist_router must never expose local setup endpoints even if userscript_path is set.
    let remote_db = dir.path().join("remote.sqlite3");
    let remote = RunningServer::start(|_| {
        playlist_router_with_options(
            remote_identity(),
            SqliteStore::open(&remote_db).unwrap(),
            ServiceRuntimeOptions {
                userscript_path: Some(script_path),
                ..Default::default()
            },
        )
    })
    .await;

    for path in ["/setup/userscript", "/setup/any-music.user.js"] {
        let res = remote.client.get(remote.url(path)).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    remote.stop().await;
}
