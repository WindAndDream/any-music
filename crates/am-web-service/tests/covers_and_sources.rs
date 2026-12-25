use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use am_web_service::{
    AccountUpstreamConfig, CredentialVault, IdentityResolver, ServiceRuntimeOptions, SqliteStore,
    local_workbench_router_with_options, playlist_router, playlist_router_with_options,
};
use axum::{
    Json, Router,
    http::{HeaderMap, StatusCode as AxumStatus, Uri, header as axum_header},
    response::{IntoResponse, Response},
    routing::get,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode, header};
use rsa::{Generate, PrivateKey};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot};

const ISSUER: &str = "https://identity.example.test";
const AUDIENCE: &str = "any-music-web";
const ALICE: &str = "local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee";
const BOB: &str = "local-user:bbbbbbbb-cccc-4ddd-aeee-ffffffffffff";
const READER: &str = "local-user:cccccccc-dddd-4eee-afff-000000000000";

fn keys() -> &'static (String, EncodingKey) {
    static KEYS: OnceLock<(String, EncodingKey)> = OnceLock::new();
    KEYS.get_or_init(|| {
        let key = PrivateKey::generate();
        let public = key
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap();
        let private = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        (
            public,
            EncodingKey::from_rsa_pem(private.as_bytes()).unwrap(),
        )
    })
}

fn identity() -> IdentityResolver {
    let bindings = json!([
        {
            "subject": "alice",
            "localUserId": ALICE,
            "permissions": ["playlists:read", "playlists:write", "library:read", "library:write"]
        },
        {
            "subject": "bob",
            "localUserId": BOB,
            "permissions": ["playlists:read", "playlists:write", "library:read", "library:write"]
        },
        {
            "subject": "reader",
            "localUserId": READER,
            "permissions": ["playlists:read"]
        },
    ]);
    IdentityResolver::new(
        ISSUER,
        AUDIENCE,
        keys().0.as_bytes(),
        &bindings.to_string().into_bytes(),
    )
    .unwrap()
}

fn bearer(subject: &str) -> String {
    let now = get_current_timestamp();
    let claims = json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": subject,
        "iat": now,
        "exp": now + 120,
    });
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some("at+jwt".to_owned());
    encode(&header, &claims, &keys().1).unwrap()
}

fn sample_jpeg_bytes(extra_len: usize) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    bytes.resize(bytes.len() + extra_len, 0x42);
    bytes.extend_from_slice(&[0xff, 0xd9]);
    bytes
}

fn sample_png_bytes() -> Vec<u8> {
    vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0]
}

fn sample_webp_bytes() -> Vec<u8> {
    let mut bytes = b"RIFF\x04\x00\x00\x00WEBP".to_vec();
    bytes.extend_from_slice(&[0x56, 0x50, 0x38, 0x20]);
    bytes
}

#[tokio::test]
async fn covers_enforce_mime_magic_bytes_owner_isolation_quotas_and_retain() {
    let directory = tempdir().unwrap();
    let db_path = directory.path().join("covers.sqlite3");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel::<()>();
    let app = playlist_router(identity(), SqliteStore::open(&db_path).unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let base = format!("http://{addr}");
    let alice = bearer("alice");
    let bob = bearer("bob");
    let reader = bearer("reader");

    let forbidden = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&reader)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(sample_jpeg_bytes(32))
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    let html_upload = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/svg+xml")
        .body("<svg></svg>")
        .send()
        .await
        .unwrap();
    assert_eq!(html_upload.status(), StatusCode::BAD_REQUEST);

    let mismatch_upload = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(sample_png_bytes())
        .send()
        .await
        .unwrap();
    assert_eq!(mismatch_upload.status(), StatusCode::BAD_REQUEST);

    let oversized_upload = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(sample_jpeg_bytes(512 * 1024 + 16))
        .send()
        .await
        .unwrap();
    assert_eq!(oversized_upload.status(), StatusCode::CONFLICT);
    assert_eq!(
        oversized_upload.json::<Value>().await.unwrap()["error"]["code"],
        "limit-exceeded"
    );

    let jpeg_bytes = sample_jpeg_bytes(64);
    let uploaded_jpeg = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(jpeg_bytes.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(uploaded_jpeg.status(), StatusCode::CREATED);
    let etag = uploaded_jpeg
        .headers()
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let jpeg_body: Value = uploaded_jpeg.json().await.unwrap();
    let cover_id = jpeg_body["cover"]["coverId"].as_str().unwrap().to_owned();
    assert!(cover_id.starts_with("playlist-cover:"));

    let uploaded_png: Value = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/png")
        .body(sample_png_bytes())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let png_id = uploaded_png["cover"]["coverId"]
        .as_str()
        .unwrap()
        .to_owned();

    let uploaded_webp: Value = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&alice)
        .header(header::CONTENT_TYPE, "image/webp")
        .body(sample_webp_bytes())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let webp_id = uploaded_webp["cover"]["coverId"]
        .as_str()
        .unwrap()
        .to_owned();

    let fetched = client
        .get(format!("{base}/api/v1/covers/{cover_id}"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(
        fetched.bytes().await.unwrap().as_ref(),
        jpeg_bytes.as_slice()
    );

    let not_modified = client
        .get(format!("{base}/api/v1/covers/{cover_id}"))
        .bearer_auth(&alice)
        .header(header::IF_NONE_MATCH, &etag)
        .send()
        .await
        .unwrap();
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);

    assert_eq!(
        client
            .get(format!("{base}/api/v1/covers/{cover_id}"))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    let created_pl: Value = client
        .post(format!("{base}/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "With Cover" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pl_id = created_pl["playlist"]["id"].as_str().unwrap();
    assert_eq!(
        client
            .patch(format!("{base}/api/v1/playlists/{pl_id}"))
            .bearer_auth(&alice)
            .json(&json!({ "coverId": cover_id, "expectedRevision": 1 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    let retain_resp: Value = client
        .post(format!("{base}/api/v1/covers/retain"))
        .bearer_auth(&alice)
        .json(&json!({ "coverIds": [png_id] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(retain_resp["removedCount"], 1);
    assert_eq!(
        client
            .get(format!("{base}/api/v1/covers/{webp_id}"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    tx.send(()).unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn bilibili_account_qr_login_encrypted_cookies_http_proxy_and_range_media_grants() {
    let qr_confirmed = Arc::new(AtomicBool::new(false));
    let qr_flag = qr_confirmed.clone();

    // Mock upstream Bilibili passport, API, and CDN server.
    const TEST_QR_KEY: &str = "example-qr-token";
    const TEST_SESSION_COOKIE: &str = "mock_bili_session=ok";
    let mock_router = Router::new()
        .route(
            "/x/passport-login/web/qrcode/generate",
            get(|| async {
                Json(json!({
                    "code": 0,
                    "data": {
                        "url": format!("https://account.bilibili.com/h5/account-h5/auth/scan-web?qrcode_key={TEST_QR_KEY}"),
                        "qrcode_key": TEST_QR_KEY
                    }
                }))
            }),
        )
        .route(
            "/x/passport-login/web/qrcode/poll",
            get(move |uri: Uri| {
                let flag = qr_flag.clone();
                async move {
                    assert_eq!(uri.query(), Some(format!("qrcode_key={TEST_QR_KEY}").as_str()));
                    if !flag.load(Ordering::SeqCst) {
                        return Json(json!({ "code": 0, "data": { "code": 86101 } })).into_response();
                    }
                    Response::builder()
                        .status(AxumStatus::OK)
                        .header(axum_header::CONTENT_TYPE, "application/json")
                        .header(
                            axum_header::SET_COOKIE,
                            format!("{TEST_SESSION_COOKIE}; Path=/; HttpOnly"),
                        )
                        .header(axum_header::SET_COOKIE, "DedeUserID=424242; Path=/")
                        .body(axum::body::Body::from(
                            json!({ "code": 0, "data": { "code": 0 } }).to_string(),
                        ))
                        .unwrap()
                }
            }),
        )
        .route(
            "/x/web-interface/nav",
            get(|headers: HeaderMap| async move {
                let cookie = headers
                    .get(axum_header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if cookie.contains(TEST_SESSION_COOKIE) {
                    Json(json!({
                        "code": 0,
                        "data": {
                            "isLogin": true,
                            "mid": 424242,
                            "uname": "BiliTester",
                            "face": "https://i0.hdslb.com/face.jpg",
                            "wbi_img": {
                                "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                                "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"
                            }
                        }
                    }))
                } else {
                    Json(json!({ "code": -101, "data": { "isLogin": false } }))
                }
            }),
        )
        .route(
            "/media/audio.m4s",
            get(|headers: HeaderMap| async move {
                let cookie = headers
                    .get(axum_header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let referer = headers
                    .get(axum_header::REFERER)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !cookie.contains(TEST_SESSION_COOKIE)
                    || referer != "https://www.bilibili.com/"
                {
                    return AxumStatus::FORBIDDEN.into_response();
                }
                let payload = b"0123456789abcdef";
                if headers
                    .get(axum_header::RANGE)
                    .and_then(|v| v.to_str().ok())
                    == Some("bytes=2-5")
                {
                    return Response::builder()
                        .status(AxumStatus::PARTIAL_CONTENT)
                        .header(axum_header::CONTENT_TYPE, "audio/mp4")
                        .header(axum_header::CONTENT_RANGE, "bytes 2-5/16")
                        .header(axum_header::ACCEPT_RANGES, "bytes")
                        .header(axum_header::CONTENT_LENGTH, "4")
                        .body(axum::body::Body::from(&payload[2..6]))
                        .unwrap();
                }
                Response::builder()
                    .status(AxumStatus::OK)
                    .header(axum_header::CONTENT_TYPE, "audio/mp4")
                    .header(axum_header::ACCEPT_RANGES, "bytes")
                    .header(axum_header::CONTENT_LENGTH, "16")
                    .body(axum::body::Body::from(&payload[..]))
                    .unwrap()
            }),
        );

    let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_addr = mock_listener.local_addr().unwrap();
    let mock_base = format!("http://{mock_addr}");
    let mock_server = tokio::spawn(async move {
        axum::serve(mock_listener, mock_router).await.unwrap();
    });

    let directory = tempdir().unwrap();
    let db_path = directory.path().join("accounts.sqlite3");
    let key_path = directory.path().join("credential.key");
    let vault = CredentialVault::load_or_create_key_file(&key_path).unwrap();
    let upstream = AccountUpstreamConfig {
        bilibili_passport_base: mock_base.clone(),
        bilibili_api_base: mock_base.clone(),
        netease_base: mock_base.clone(),
        extra_allowed_host: Some("127.0.0.1".into()),
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel::<()>();
    let app = playlist_router_with_options(
        identity(),
        SqliteStore::open(&db_path).unwrap(),
        ServiceRuntimeOptions {
            vault: Some(vault.clone()),
            upstream: upstream.clone(),
            cors_origins: vec![],
        },
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let base = format!("http://{addr}");
    let alice = bearer("alice");
    let bob = bearer("bob");

    // 1. Create pending Bilibili account draft for Alice.
    let created: Value = client
        .post(format!("{base}/api/v1/accounts"))
        .bearer_auth(&alice)
        .json(&json!({ "platformId": "bilibili", "name": "主号", "pending": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let account_id = created["account"]["id"].as_str().unwrap().to_owned();
    assert_eq!(created["account"]["platformId"], "bilibili");
    assert_eq!(created["account"]["pending"], true);

    // 2. Start QR login -> waiting -> confirm -> signed-in commits encrypted CookieStore.
    let started: Value = client
        .post(format!("{base}/api/v1/accounts/{account_id}/qr/start"))
        .bearer_auth(&alice)
        .json(&json!({ "loginId": "login-1" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(started["status"], "waiting");
    assert!(
        started["qrContent"]
            .as_str()
            .unwrap()
            .contains("qrcode_key=")
    );

    let waiting: Value = client
        .post(format!("{base}/api/v1/accounts/{account_id}/qr/poll"))
        .bearer_auth(&alice)
        .json(&json!({ "loginId": "login-1" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(waiting["status"], "waiting");

    qr_confirmed.store(true, Ordering::SeqCst);
    let signed_in: Value = client
        .post(format!("{base}/api/v1/accounts/{account_id}/qr/poll"))
        .bearer_auth(&alice)
        .json(&json!({ "loginId": "login-1" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(signed_in["status"], "signed-in");
    assert_eq!(signed_in["account"]["platformUserId"], "424242");
    assert_eq!(signed_in["account"]["platformNickname"], "BiliTester");
    assert_eq!(signed_in["account"]["status"], "ready");
    assert_eq!(signed_in["account"]["pending"], false);

    // 3. Tenant isolation: Bob cannot list, proxy, or delete Alice's account.
    let bob_list: Value = client
        .get(format!("{base}/api/v1/accounts"))
        .bearer_auth(&bob)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(bob_list["accounts"].as_array().unwrap().len(), 0);
    assert_eq!(
        client
            .post(format!("{base}/api/v1/accounts/{account_id}/http"))
            .bearer_auth(&bob)
            .json(&json!({ "url": format!("{mock_base}/x/web-interface/nav") }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // 4. Restart server to verify ChaCha20-Poly1305 encrypted credentials survive restart.
    tx.send(()).unwrap();
    server.await.unwrap();

    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let (tx2, rx2) = oneshot::channel::<()>();
    let app2 = playlist_router_with_options(
        identity(),
        SqliteStore::open(&db_path).unwrap(),
        ServiceRuntimeOptions {
            vault: Some(CredentialVault::load_key_file(&key_path).unwrap()),
            upstream,
            cors_origins: vec![],
        },
    );
    let server2 = tokio::spawn(async move {
        axum::serve(listener2, app2)
            .with_graceful_shutdown(async {
                let _ = rx2.await;
            })
            .await
            .unwrap();
    });
    let base2 = format!("http://{addr2}");

    // Account HTTP proxy uses restored CookieStore and rejects forbidden Cookie override headers.
    assert_eq!(
        client
            .post(format!("{base2}/api/v1/accounts/{account_id}/http"))
            .bearer_auth(&alice)
            .json(&json!({
                "url": format!("{mock_base}/x/web-interface/nav"),
                "headers": { "Cookie": "evil=1" }
            }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let nav_resp: Value = client
        .post(format!("{base2}/api/v1/accounts/{account_id}/http"))
        .bearer_auth(&alice)
        .json(&json!({ "url": format!("{mock_base}/x/web-interface/nav") }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(nav_resp["status"], 200);
    let nav_body: Value = serde_json::from_str(nav_resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(nav_body["data"]["uname"], "BiliTester");

    // 5. Media grant streams Range/206 with account CookieStore + Referer, and revokes on delete.
    let grant: Value = client
        .post(format!("{base2}/api/v1/media/grants"))
        .bearer_auth(&alice)
        .json(&json!({
            "accountId": account_id,
            "url": format!("{mock_base}/media/audio.m4s"),
            "headers": { "Referer": "https://www.bilibili.com/" }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let media_url = format!("{base2}/{}", grant["url"].as_str().unwrap());

    let range_resp = client
        .get(&media_url)
        .header(header::RANGE, "bytes=2-5")
        .send()
        .await
        .unwrap();
    assert_eq!(range_resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(range_resp.headers()[header::CONTENT_RANGE], "bytes 2-5/16");
    assert_eq!(range_resp.bytes().await.unwrap().as_ref(), b"2345");

    // Deleting account immediately revokes active media grants.
    assert_eq!(
        client
            .delete(format!("{base2}/api/v1/accounts/{account_id}"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client.get(&media_url).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    tx2.send(()).unwrap();
    server2.await.unwrap();
    mock_server.abort();
}

#[tokio::test]
async fn local_mode_allows_userscript_and_tauri_clients_while_blocking_cross_site_web() {
    let directory = tempdir().unwrap();
    let db_path = directory.path().join("local-clients.sqlite3");
    let dist = directory.path().join("dist");
    std::fs::create_dir(&dist).unwrap();
    std::fs::write(dist.join("index.html"), "Unified Web").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = oneshot::channel::<()>();
    let app = local_workbench_router_with_options(
        port,
        &dist,
        SqliteStore::open(&db_path).unwrap(),
        ServiceRuntimeOptions::default(),
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let url = format!("http://127.0.0.1:{port}/api/v1/accounts");

    // Privileged userscript GM_xmlhttpRequest (no Origin, no cross-site Sec-Fetch-Site).
    assert_eq!(
        client
            .get(&url)
            .header("x-any-music-client", "userscript")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Cross-site webpage trying to spoof X-Any-Music-Client is rejected.
    assert_eq!(
        client
            .get(&url)
            .header("x-any-music-client", "userscript")
            .header("origin", "https://evil.example.test")
            .header("sec-fetch-site", "cross-site")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // Tauri renderer origins (release & devUrl) get CORS headers and local access.
    for tauri_origin in ["http://tauri.localhost", "http://127.0.0.1:21420"] {
        let tauri_resp = client
            .get(&url)
            .header("x-any-music-client", "tauri")
            .header("origin", tauri_origin)
            .send()
            .await
            .unwrap();
        assert_eq!(tauri_resp.status(), StatusCode::OK);
        assert_eq!(
            tauri_resp.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            tauri_origin
        );
    }

    tx.send(()).unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn bilibili_proxy_bootstraps_and_persists_buvid_cookies_for_search() {
    let spi_calls = Arc::new(AtomicUsize::new(0));
    let spi_counter = spi_calls.clone();

    const TEST_QR_KEY: &str = "example-buvid-qr";
    const TEST_SESSION_COOKIE: &str = "mock_bili_session=ok";
    let mock_router = Router::new()
        .route(
            "/x/passport-login/web/qrcode/generate",
            get(|| async {
                Json(json!({
                    "code": 0,
                    "data": {
                        "url": format!("https://account.bilibili.com/h5/account-h5/auth/scan-web?qrcode_key={TEST_QR_KEY}"),
                        "qrcode_key": TEST_QR_KEY
                    }
                }))
            }),
        )
        .route(
            "/x/passport-login/web/qrcode/poll",
            get(|| async {
                Response::builder()
                    .status(AxumStatus::OK)
                    .header(axum_header::CONTENT_TYPE, "application/json")
                    .header(
                        axum_header::SET_COOKIE,
                        format!("{TEST_SESSION_COOKIE}; Path=/; HttpOnly"),
                    )
                    .header(axum_header::SET_COOKIE, "DedeUserID=424242; Path=/")
                    .body(axum::body::Body::from(
                        json!({ "code": 0, "data": { "code": 0 } }).to_string(),
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/x/web-interface/nav",
            get(|| async {
                Json(json!({
                    "code": 0,
                    "data": { "isLogin": true, "mid": 424242, "uname": "BiliTester" }
                }))
            }),
        )
        .route(
            "/x/frontend/finger/spi",
            get(move |headers: HeaderMap| {
                let counter = spi_counter.clone();
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(
                        headers
                            .get(axum_header::REFERER)
                            .and_then(|v| v.to_str().ok()),
                        Some("https://www.bilibili.com/")
                    );
                    Json(json!({
                        "code": 0,
                        "data": { "b_3": "TEST-BUVID3-VALUE", "b_4": "TEST-BUVID4-VALUE" }
                    }))
                }
            }),
        )
        .route(
            "/x/web-interface/wbi/search/type",
            get(|headers: HeaderMap| async move {
                let cookie = headers
                    .get(axum_header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let referer = headers
                    .get(axum_header::REFERER)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !cookie.contains("buvid3=TEST-BUVID3-VALUE")
                    || !cookie.contains("buvid4=TEST-BUVID4-VALUE")
                    || referer != "https://www.bilibili.com/"
                {
                    return Json(json!({
                        "code": 0,
                        "data": { "v_voucher": "voucher_missing_buvid_or_referer" }
                    }));
                }
                Json(json!({
                    "code": 0,
                    "data": {
                        "page": 1,
                        "pagesize": 30,
                        "numResults": 1,
                        "result": [{ "bvid": "BV1xx411c7m0", "title": "Song", "mid": 1, "author": "UP" }]
                    }
                }))
            }),
        );

    let mock_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_addr = mock_listener.local_addr().unwrap();
    let mock_base = format!("http://{mock_addr}");
    let mock_server = tokio::spawn(async move {
        axum::serve(mock_listener, mock_router).await.unwrap();
    });

    let directory = tempdir().unwrap();
    let db_path = directory.path().join("buvid.sqlite3");
    let key_path = directory.path().join("credential.key");
    let vault = CredentialVault::load_or_create_key_file(&key_path).unwrap();
    let upstream = AccountUpstreamConfig {
        bilibili_passport_base: mock_base.clone(),
        bilibili_api_base: mock_base.clone(),
        netease_base: mock_base.clone(),
        extra_allowed_host: Some("127.0.0.1".into()),
    };

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel::<()>();
    let app = playlist_router_with_options(
        identity(),
        SqliteStore::open(&db_path).unwrap(),
        ServiceRuntimeOptions {
            vault: Some(vault),
            upstream: upstream.clone(),
            cors_origins: vec![],
        },
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let base = format!("http://{addr}");
    let alice = bearer("alice");

    let created: Value = client
        .post(format!("{base}/api/v1/accounts"))
        .bearer_auth(&alice)
        .json(&json!({ "platformId": "bilibili", "name": "搜索号", "pending": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let account_id = created["account"]["id"].as_str().unwrap().to_owned();

    client
        .post(format!("{base}/api/v1/accounts/{account_id}/qr/start"))
        .bearer_auth(&alice)
        .json(&json!({ "loginId": "login-buvid" }))
        .send()
        .await
        .unwrap();
    let signed_in: Value = client
        .post(format!("{base}/api/v1/accounts/{account_id}/qr/poll"))
        .bearer_auth(&alice)
        .json(&json!({ "loginId": "login-buvid" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(signed_in["status"], "signed-in");
    assert_eq!(spi_calls.load(Ordering::SeqCst), 1);

    // Restart server to verify buvid3/buvid4 survived persistence without re-fetching spi.
    tx.send(()).unwrap();
    server.await.unwrap();

    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let (tx2, rx2) = oneshot::channel::<()>();
    let app2 = playlist_router_with_options(
        identity(),
        SqliteStore::open(&db_path).unwrap(),
        ServiceRuntimeOptions {
            vault: Some(CredentialVault::load_key_file(&key_path).unwrap()),
            upstream,
            cors_origins: vec![],
        },
    );
    let server2 = tokio::spawn(async move {
        axum::serve(listener2, app2)
            .with_graceful_shutdown(async {
                let _ = rx2.await;
            })
            .await
            .unwrap();
    });
    let base2 = format!("http://{addr2}");

    // Even without an explicit caller Referer header, am-web-service supplies Bilibili's
    // Referer alongside persisted buvid3/buvid4 cookies.
    let search_resp: Value = client
        .post(format!("{base2}/api/v1/accounts/{account_id}/http"))
        .bearer_auth(&alice)
        .json(&json!({
            "url": format!("{mock_base}/x/web-interface/wbi/search/type?search_type=video&keyword=test")
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(search_resp["status"], 200);
    let search_body: Value = serde_json::from_str(search_resp["body"].as_str().unwrap()).unwrap();
    assert_eq!(search_body["data"]["page"], 1);
    assert_eq!(search_body["data"]["numResults"], 1);
    assert_eq!(spi_calls.load(Ordering::SeqCst), 1);

    tx2.send(()).unwrap();
    server2.await.unwrap();
    mock_server.abort();
}
