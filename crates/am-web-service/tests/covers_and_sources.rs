use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use am_web_service::{
    GatewayFuture, GatewayMediaKind, GatewayMediaQuality, GatewayTrack, GatewayTrackArtist,
    GatewayTrackSource, IdentityResolver, MediaLoadingStrategy, ReadOnlySourceCapabilities,
    ReadOnlySourceDescriptor, ReadOnlySourceProvider, SourceGatewayBudget, SourceGatewayError,
    SourceGatewayRegistry, SourceMediaResolution, SourceSearchPage, SourceSearchQuery, SqliteStore,
    playlist_router, playlist_router_with_sources,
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

struct SyntheticSource {
    descriptor: ReadOnlySourceDescriptor,
    delay: Duration,
    bad_url: bool,
}

impl ReadOnlySourceProvider for SyntheticSource {
    fn descriptor(&self) -> &ReadOnlySourceDescriptor {
        &self.descriptor
    }

    fn search<'a>(
        &'a self,
        query: &'a SourceSearchQuery,
    ) -> GatewayFuture<'a, Result<SourceSearchPage, SourceGatewayError>> {
        Box::pin(async move {
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            if query.query.contains("empty") {
                return Ok(SourceSearchPage {
                    items: vec![],
                    page_number: query.page,
                    page_size: query.page_size,
                    total: Some(0),
                    has_more: false,
                });
            }
            Ok(SourceSearchPage {
                items: vec![GatewayTrack {
                    id: format!("{}:audio:item-{}", self.descriptor.id, query.page),
                    title: format!("Gateway Song ({})", query.query),
                    artists: vec![GatewayTrackArtist {
                        id: Some("artist-1".to_owned()),
                        name: "Synthetic Artist".to_owned(),
                    }],
                    artwork_url: Some("https://cdn.example.test/cover.jpg".to_owned()),
                    duration_ms: Some(123_000),
                    description: Some("Read-only gateway fixture".to_owned()),
                    source_tags: vec!["synthetic".to_owned()],
                    source: GatewayTrackSource {
                        plugin_id: self.descriptor.id.clone(),
                        media_kind: GatewayMediaKind::Audio,
                        resource_id: format!("item-{}", query.page),
                        part_id: None,
                        page_url: Some("https://catalog.example.test/item/1".to_owned()),
                    },
                }],
                page_number: query.page,
                page_size: query.page_size,
                total: Some(2),
                has_more: query.page < 2,
            })
        })
    }

    fn resolve_media<'a>(
        &'a self,
        resource_id: &'a str,
        quality_id: Option<&'a str>,
    ) -> GatewayFuture<'a, Result<SourceMediaResolution, SourceGatewayError>> {
        Box::pin(async move {
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            if resource_id == "missing" {
                return Err(SourceGatewayError::NotFound);
            }
            let high = GatewayMediaQuality {
                id: "high".to_owned(),
                label: "320 kbps".to_owned(),
                rank: 2,
                bitrate: Some(320_000),
                codec: Some("audio/mpeg".to_owned()),
            };
            let standard = GatewayMediaQuality {
                id: "standard".to_owned(),
                label: "128 kbps".to_owned(),
                rank: 1,
                bitrate: Some(128_000),
                codec: Some("audio/mpeg".to_owned()),
            };
            let selected = match quality_id {
                None | Some("high") => high.clone(),
                Some("standard") => standard.clone(),
                Some(_) => return Err(SourceGatewayError::InvalidInput("不支持请求的音质标识。")),
            };
            let url = if self.bad_url {
                "file:///etc/passwd".to_owned()
            } else {
                format!(
                    "https://media.example.test/streams/{resource_id}/{}.mp3",
                    selected.id
                )
            };
            Ok(SourceMediaResolution {
                url,
                backup_urls: vec!["https://backup.example.test/stream.mp3".to_owned()],
                mime_type: "audio/mpeg".to_owned(),
                quality: selected,
                available_qualities: vec![high, standard],
                duration_ms: Some(123_000),
                loading_strategy: MediaLoadingStrategy::Range,
            })
        })
    }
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

    // 1. Reader without playlists:write cannot upload covers.
    let forbidden = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&reader)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(sample_jpeg_bytes(32))
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    // 2. Reject invalid MIME, MIME mismatch, non-image HTML/SVG, and oversized payloads.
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

    // 3. Valid JPEG, PNG, and WebP uploads succeed with stable coverIds and ETag.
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
    assert_eq!(jpeg_body["cover"]["mimeType"], "image/jpeg");
    assert_eq!(jpeg_body["cover"]["sizeBytes"], jpeg_bytes.len());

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

    // 4. Owner reads back exact bytes + Content-Type + no-store + nosniff + 304 on ETag match.
    let fetched = client
        .get(format!("{base}/api/v1/covers/{cover_id}"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(fetched.status(), StatusCode::OK);
    assert_eq!(fetched.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(fetched.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(fetched.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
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

    // 5. Cross-tenant isolation: Bob cannot read or delete Alice's cover, and invalid IDs fail with 400.
    let bob_get = client
        .get(format!("{base}/api/v1/covers/{cover_id}"))
        .bearer_auth(&bob)
        .send()
        .await
        .unwrap();
    assert_eq!(bob_get.status(), StatusCode::NOT_FOUND);

    let bob_del = client
        .delete(format!("{base}/api/v1/covers/{cover_id}"))
        .bearer_auth(&bob)
        .send()
        .await
        .unwrap();
    assert_eq!(bob_del.status(), StatusCode::NOT_FOUND);

    let invalid_id = client
        .get(format!("{base}/api/v1/covers/..%2Fsecret.png"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(invalid_id.status(), StatusCode::BAD_REQUEST);

    // 6. Attach jpeg cover_id to a playlist; retain([]) preserves referenced cover while pruning orphans.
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
    let patched = client
        .patch(format!("{base}/api/v1/playlists/{pl_id}"))
        .bearer_auth(&alice)
        .json(&json!({ "coverId": cover_id, "expectedRevision": 1 }))
        .send()
        .await
        .unwrap();
    assert_eq!(patched.status(), StatusCode::OK);

    // Retain explicitly keeps png_id, playlist reference protects cover_id, webp_id is pruned.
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
            .get(format!("{base}/api/v1/covers/{cover_id}"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        client
            .get(format!("{base}/api/v1/covers/{png_id}"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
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

    // 7. Explicit DELETE removes the owned cover.
    let deleted = client
        .delete(format!("{base}/api/v1/covers/{png_id}"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::OK);
    assert_eq!(
        client
            .get(format!("{base}/api/v1/covers/{png_id}"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // 8. Enforce per-owner 8 MiB cover quota (16 * 500 KiB = 8000 KiB fits, 17th fails with 409 limit-exceeded).
    let chunk = sample_jpeg_bytes(500 * 1024);
    for _ in 0..16 {
        let resp = client
            .post(format!("{base}/api/v1/covers"))
            .bearer_auth(&bob)
            .header(header::CONTENT_TYPE, "image/jpeg")
            .body(chunk.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);
    }
    let over_quota = client
        .post(format!("{base}/api/v1/covers"))
        .bearer_auth(&bob)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .body(chunk)
        .send()
        .await
        .unwrap();
    assert_eq!(over_quota.status(), StatusCode::CONFLICT);
    assert_eq!(
        over_quota.json::<Value>().await.unwrap()["error"]["code"],
        "limit-exceeded"
    );

    tx.send(()).unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn source_gateway_defaults_empty_and_enforces_budgets_and_readonly_contracts() {
    let directory = tempdir().unwrap();
    let default_db = directory.path().join("default.sqlite3");

    // 1. Default router exposes an empty source list (no third-party egress by default).
    let default_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let default_addr = default_listener.local_addr().unwrap();
    let (d_tx, d_rx) = oneshot::channel::<()>();
    let default_app = playlist_router(identity(), SqliteStore::open(&default_db).unwrap());
    let default_server = tokio::spawn(async move {
        axum::serve(default_listener, default_app)
            .with_graceful_shutdown(async {
                let _ = d_rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let alice = bearer("alice");
    let reader = bearer("reader");

    let empty_list: Value = client
        .get(format!("http://{default_addr}/api/v1/sources"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(empty_list, json!({ "sources": [] }));

    // Reader without library:read is forbidden from source gateway endpoints.
    assert_eq!(
        client
            .get(format!("http://{default_addr}/api/v1/sources"))
            .bearer_auth(&reader)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    d_tx.send(()).unwrap();
    default_server.await.unwrap();

    // 2. Registered bounded read-only providers enforce queries, pages, timeouts, and URL hygiene.
    let gateway_db = directory.path().join("gateway.sqlite3");
    let fast_provider = Arc::new(SyntheticSource {
        descriptor: ReadOnlySourceDescriptor {
            id: "catalog-demo".to_owned(),
            name: "Synthetic Catalog".to_owned(),
            description: Some("Bounded read-only test source".to_owned()),
            capabilities: ReadOnlySourceCapabilities {
                search: true,
                resolve_media: true,
            },
            budget: SourceGatewayBudget {
                max_query_utf16: 32,
                max_page_size: 10,
                max_page_number: 5,
                max_response_bytes: 64 * 1024,
                request_timeout_ms: 1_000,
            },
        },
        delay: Duration::ZERO,
        bad_url: false,
    });
    let slow_provider = Arc::new(SyntheticSource {
        descriptor: ReadOnlySourceDescriptor {
            id: "slow-demo".to_owned(),
            name: "Slow Source".to_owned(),
            description: None,
            capabilities: ReadOnlySourceCapabilities {
                search: true,
                resolve_media: true,
            },
            budget: SourceGatewayBudget {
                request_timeout_ms: 100,
                ..SourceGatewayBudget::default()
            },
        },
        delay: Duration::from_millis(300),
        bad_url: false,
    });
    let unsafe_url_provider = Arc::new(SyntheticSource {
        descriptor: ReadOnlySourceDescriptor {
            id: "unsafe-demo".to_owned(),
            name: "Unsafe Source".to_owned(),
            description: None,
            capabilities: ReadOnlySourceCapabilities {
                search: false,
                resolve_media: true,
            },
            budget: SourceGatewayBudget::default(),
        },
        delay: Duration::ZERO,
        bad_url: true,
    });
    let registry = SourceGatewayRegistry::from_providers([
        fast_provider as Arc<dyn ReadOnlySourceProvider>,
        slow_provider as Arc<dyn ReadOnlySourceProvider>,
        unsafe_url_provider as Arc<dyn ReadOnlySourceProvider>,
    ])
    .unwrap();

    let gw_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gw_addr = gw_listener.local_addr().unwrap();
    let (g_tx, g_rx) = oneshot::channel::<()>();
    let gw_app = playlist_router_with_sources(
        identity(),
        SqliteStore::open(&gateway_db).unwrap(),
        registry,
    );
    let gw_server = tokio::spawn(async move {
        axum::serve(gw_listener, gw_app)
            .with_graceful_shutdown(async {
                let _ = g_rx.await;
            })
            .await
            .unwrap();
    });
    let base = format!("http://{gw_addr}");

    let list: Value = client
        .get(format!("{base}/api/v1/sources"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["sources"].as_array().unwrap().len(), 3);

    // Valid search & resolve succeed.
    let search_page: Value = client
        .post(format!("{base}/api/v1/sources/catalog-demo/search"))
        .bearer_auth(&alice)
        .json(&json!({ "query": "piano", "page": 1, "pageSize": 5 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(search_page["items"][0]["id"], "catalog-demo:audio:item-1");
    assert_eq!(search_page["hasMore"], true);

    let resolved: Value = client
        .post(format!("{base}/api/v1/sources/catalog-demo/resolve"))
        .bearer_auth(&alice)
        .json(&json!({ "resourceId": "item-1", "qualityId": "standard" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        resolved["media"]["url"],
        "https://media.example.test/streams/item-1/standard.mp3"
    );
    assert_eq!(resolved["media"]["quality"]["id"], "standard");

    // Budget enforcement: query length, page bounds, capability disablement, timeout, and unsafe file:// URL.
    assert_eq!(
        client
            .post(format!("{base}/api/v1/sources/catalog-demo/search"))
            .bearer_auth(&alice)
            .json(&json!({ "query": "x".repeat(40), "page": 1 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .post(format!("{base}/api/v1/sources/catalog-demo/search"))
            .bearer_auth(&alice)
            .json(&json!({ "query": "ok", "page": 6 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .post(format!("{base}/api/v1/sources/unsafe-demo/search"))
            .bearer_auth(&alice)
            .json(&json!({ "query": "ok" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .post(format!("{base}/api/v1/sources/slow-demo/search"))
            .bearer_auth(&alice)
            .json(&json!({ "query": "ok" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::REQUEST_TIMEOUT
    );
    // Provider returning file:// URL is rejected at the gateway boundary.
    assert_eq!(
        client
            .post(format!("{base}/api/v1/sources/unsafe-demo/resolve"))
            .bearer_auth(&alice)
            .json(&json!({ "resourceId": "item-1" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );

    // Unsupported methods return exact Allow headers.
    let bad_method = client
        .get(format!("{base}/api/v1/sources/catalog-demo/search"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_method.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(bad_method.headers()[header::ALLOW], "POST");

    g_tx.send(()).unwrap();
    gw_server.await.unwrap();
}
