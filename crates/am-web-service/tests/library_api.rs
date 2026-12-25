use std::{path::Path, sync::OnceLock, time::Duration};

use am_web_service::{IdentityResolver, SqliteStore, local_workbench_router, playlist_router};
use axum::Router;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode};
use rsa::{Generate, PrivateKey};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};

const ISSUER: &str = "https://identity.example.test";
const AUDIENCE: &str = "any-music-web";
const ALICE: &str = "local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee";
const BOB: &str = "local-user:bbbbbbbb-cccc-4ddd-aeee-ffffffffffff";
const COVER_ID: &str = "playlist-cover:11111111-2222-4333-8444-555555555555";
const ACQ_ACCOUNT_ID: &str = "22222222-3333-4444-8555-666666666666";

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
            "permissions": [
                "playlists:read",
                "playlists:create",
                "playlists:write",
                "library:read",
                "library:write"
            ]
        },
        {
            "subject": "bob",
            "localUserId": BOB,
            "permissions": [
                "playlists:read",
                "playlists:create",
                "playlists:write",
                "library:read",
                "library:write"
            ]
        },
        {
            "subject": "alice-playlists-read",
            "localUserId": ALICE,
            "permissions": ["playlists:read"]
        },
        {
            "subject": "alice-playlists-create",
            "localUserId": ALICE,
            "permissions": ["playlists:create"]
        },
        {
            "subject": "alice-playlists-write",
            "localUserId": ALICE,
            "permissions": ["playlists:write"]
        },
        {
            "subject": "alice-library-read",
            "localUserId": ALICE,
            "permissions": ["library:read"]
        },
        {
            "subject": "alice-library-write",
            "localUserId": ALICE,
            "permissions": ["library:write"]
        }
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

fn sample_track_payload(track_id: &str, title: &str, favorited_at_ms: Option<i64>) -> Value {
    let mut body = json!({
        "track": {
            "id": track_id,
            "title": title,
            "artists": [{ "id": "artist:1", "name": "Test Artist" }],
            "artworkUrl": "https://cdn.example.test/cover.jpg",
            "durationMs": 180_000,
            "sourceDurationMs": 180_000,
            "publishedAtMs": 1_700_000_000_000_i64,
            "description": "Synthetic track",
            "sourceTags": ["ambient", "test"],
            "statistics": { "playCount": 42, "likeCount": 7 },
            "source": {
                "pluginId": "test-source",
                "mediaKind": "audio",
                "resourceId": format!("res-{track_id}"),
                "partId": "p1",
                "pageUrl": "https://music.example.test/track/1"
            },
            "acquisition": {
                "accountId": ACQ_ACCOUNT_ID,
                "accountName": "Synthetic Account",
                "acquiredAtMs": 1_700_000_000_500_i64
            }
        },
        "customName": format!("  {title}　Edit "),
        "addedAtMs": 1_700_000_001_000_i64
    });
    if let Some(fav) = favorited_at_ms {
        body["favoritedAtMs"] = json!(fav);
    }
    body
}

fn custom_track_payload(
    track_id: &str,
    title: &str,
    creator_id: &str,
    creator_name: &str,
    source_track_ids: &[&str],
) -> Value {
    let recipe: Vec<Value> = source_track_ids
        .iter()
        .map(|src| json!({ "sourceTrackId": src, "startMs": 0, "endMs": 1_000 }))
        .collect();
    json!({
        "track": {
            "id": track_id,
            "title": title,
            "artists": [{ "id": creator_id, "name": creator_name }],
            "durationMs": (source_track_ids.len() as i64) * 1_000,
            "publishedAtMs": 1_700_000_002_000_i64,
            "source": {
                "pluginId": "local-custom",
                "mediaKind": "custom",
                "resourceId": format!("custom-res-{track_id}")
            }
        },
        "favoritedAtMs": 1_700_000_002_000_i64,
        "customTrack": {
            "version": 1,
            "recipe": recipe,
            "creator": { "id": creator_id, "displayName": creator_name },
            "sourceCredits": [{ "pluginId": "test-source", "artistId": "artist:1", "artistName": "Test Artist" }],
            "createdAtMs": 1_700_000_002_000_i64
        }
    })
}

struct RunningServer {
    origin: String,
    client: Client,
    shutdown_tx: Option<oneshot::Sender<()>>,
    handle: JoinHandle<()>,
}

impl RunningServer {
    async fn start_remote(db_path: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let app = playlist_router(identity(), SqliteStore::open(db_path).unwrap());
        Self::spawn(listener, origin, app)
    }

    async fn start_local(db_path: &Path, dist: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let origin = format!("http://127.0.0.1:{port}");
        let app = local_workbench_router(port, dist, SqliteStore::open(db_path).unwrap());
        Self::spawn(listener, origin, app)
    }

    fn spawn(listener: TcpListener, origin: String, app: Router) -> Self {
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
            .build()
            .unwrap();
        Self {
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

#[tokio::test]
async fn permission_matrix_enforces_granular_grants_and_local_full_access() {
    let directory = tempdir().unwrap();
    let remote_db = directory.path().join("permissions.sqlite3");
    let server = RunningServer::start_remote(&remote_db).await;

    let alice = bearer("alice");
    let pl_read = bearer("alice-playlists-read");
    let pl_create = bearer("alice-playlists-create");
    let pl_write = bearer("alice-playlists-write");
    let lib_read = bearer("alice-library-read");
    let lib_write = bearer("alice-library-write");

    // Seed one track and one playlist with full permissions.
    let track_id = "test-source:audio:perm-1";
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{track_id}")))
            .bearer_auth(&alice)
            .json(&sample_track_payload(track_id, "Perm Song", None))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let created_pl: Value = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "Perm Mix" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pl_id = created_pl["playlist"]["id"].as_str().unwrap().to_owned();

    // 1. playlists:read can list/get playlists, but cannot create/write playlists or touch library/namespaces.
    let list_res = server
        .client
        .get(server.url("/api/v1/playlists"))
        .bearer_auth(&pl_read)
        .send()
        .await
        .unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    assert_eq!(list_res.json::<Value>().await.unwrap()["canCreate"], false);
    assert_eq!(
        server
            .client
            .get(server.url(&format!("/api/v1/playlists/{pl_id}")))
            .bearer_auth(&pl_read)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .post(server.url("/api/v1/playlists"))
            .bearer_auth(&pl_read)
            .json(&json!({ "name": "Denied" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .patch(server.url(&format!("/api/v1/playlists/{pl_id}")))
            .bearer_auth(&pl_read)
            .json(&json!({ "name": "Denied Rename" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/library"))
            .bearer_auth(&pl_read)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/namespaces/shell"))
            .bearer_auth(&pl_read)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // 2. playlists:create can only create playlists, not list/patch/delete/read library.
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/playlists"))
            .bearer_auth(&pl_create)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .post(server.url("/api/v1/playlists"))
            .bearer_auth(&pl_create)
            .json(&json!({ "name": "Created By Create-Only" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CREATED
    );
    assert_eq!(
        server
            .client
            .patch(server.url(&format!("/api/v1/playlists/{pl_id}")))
            .bearer_auth(&pl_create)
            .json(&json!({ "name": "Cannot Patch" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .delete(server.url(&format!("/api/v1/playlists/{pl_id}")))
            .bearer_auth(&pl_create)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // 3. playlists:write can create/patch/reorder/replace_tracks/delete playlists, not read/write library tracks or namespaces.
    assert_eq!(
        server
            .client
            .patch(server.url(&format!("/api/v1/playlists/{pl_id}")))
            .bearer_auth(&pl_write)
            .json(&json!({ "description": "Updated by playlists:write" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/playlists/{pl_id}/tracks")))
            .bearer_auth(&pl_write)
            .json(&json!({ "trackIds": [track_id] }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/library"))
            .bearer_auth(&pl_write)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/library/tracks/test-source:audio:denied"))
            .bearer_auth(&pl_write)
            .json(&sample_track_payload(
                "test-source:audio:denied",
                "Denied",
                None
            ))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/namespaces/shell/theme"))
            .bearer_auth(&pl_write)
            .json(&json!({ "value": { "theme": "classic" } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // 4. library:read can read /library, /playlists, and /namespaces, but cannot perform any write.
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/library"))
            .bearer_auth(&lib_read)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let lib_read_pl = server
        .client
        .get(server.url("/api/v1/playlists"))
        .bearer_auth(&lib_read)
        .send()
        .await
        .unwrap();
    assert_eq!(lib_read_pl.status(), StatusCode::OK);
    assert_eq!(
        lib_read_pl.json::<Value>().await.unwrap()["canCreate"],
        false
    );
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/namespaces/shell"))
            .bearer_auth(&lib_read)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .patch(server.url("/api/v1/library/settings"))
            .bearer_auth(&lib_read)
            .json(&json!({ "historyLimit": 10 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // 5. library:write can perform all writes (tracks, playlists, settings, history, namespaces) but NOT GET /library.
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/library"))
            .bearer_auth(&lib_write)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .client
            .patch(server.url("/api/v1/library/settings"))
            .bearer_auth(&lib_write)
            .json(&json!({ "historyLimit": 100 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/namespaces/shell/theme"))
            .bearer_auth(&lib_write)
            .json(&json!({ "value": { "theme": "classic" } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    server.stop().await;

    // 6. --local installation owner has full read/write permissions when Sec-Fetch-Site is same-origin.
    let local_db = directory.path().join("local-perm.sqlite3");
    let dist = directory.path().join("dist");
    std::fs::create_dir(&dist).unwrap();
    std::fs::write(dist.join("remote.html"), "local").unwrap();
    let local = RunningServer::start_local(&local_db, &dist).await;

    assert_eq!(
        local
            .client
            .get(local.url("/api/v1/library"))
            .header("sec-fetch-site", "cross-site")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        local
            .client
            .get(local.url("/api/v1/library"))
            .header("sec-fetch-site", "same-origin")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        local
            .client
            .put(local.url(&format!("/api/v1/library/tracks/{track_id}")))
            .header("sec-fetch-site", "same-origin")
            .json(&sample_track_payload(track_id, "Local Song", Some(1234)))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        local
            .client
            .put(local.url("/api/v1/namespaces/shell/prefs"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({ "value": { "collapsed": true } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    local.stop().await;
}

#[tokio::test]
async fn strict_cross_user_isolation_across_playlists_tracks_history_and_namespaces() {
    let directory = tempdir().unwrap();
    let db = directory.path().join("isolation.sqlite3");
    let server = RunningServer::start_remote(&db).await;
    let alice = bearer("alice");
    let bob = bearer("bob");

    let alice_track = "test-source:audio:alice-secret";
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{alice_track}")))
            .bearer_auth(&alice)
            .json(&sample_track_payload(
                alice_track,
                "Alice Track",
                Some(1000)
            ))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let alice_pl: Value = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "Alice Playlist" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let alice_pl_id = alice_pl["playlist"]["id"].as_str().unwrap();

    let bob_pl: Value = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&bob)
        .json(&json!({ "name": "Bob Playlist" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let bob_pl_id = bob_pl["playlist"]["id"].as_str().unwrap();

    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/namespaces/plugin:feature.tags/associations"))
            .bearer_auth(&alice)
            .json(&json!({ "value": { "associations": ["alice-tag"] } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Bob cannot read, update, delete, or reorder Alice's playlist.
    assert_eq!(
        server
            .client
            .get(server.url(&format!("/api/v1/playlists/{alice_pl_id}")))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .client
            .patch(server.url(&format!("/api/v1/playlists/{alice_pl_id}")))
            .bearer_auth(&bob)
            .json(&json!({ "name": "Hijacked" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .client
            .delete(server.url(&format!("/api/v1/playlists/{alice_pl_id}")))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/playlists/order"))
            .bearer_auth(&bob)
            .json(&json!({ "playlistIds": [alice_pl_id] }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Bob cannot attach Alice's track to Bob's playlist, reference it in history/custom track, or delete it.
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/playlists/{bob_pl_id}/tracks")))
            .bearer_auth(&bob)
            .json(&json!({ "trackIds": [alice_track] }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/history/{alice_track}")))
            .bearer_auth(&bob)
            .json(&json!({
                "startedAtMs": 1000,
                "updatedAtMs": 2000,
                "positionMs": 500,
                "completed": false
            }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/library/tracks/local:custom:bob-steal"))
            .bearer_auth(&bob)
            .json(&custom_track_payload(
                "local:custom:bob-steal",
                "Bob Steal",
                BOB,
                "Bob",
                &[alice_track],
            ))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .client
            .delete(server.url(&format!("/api/v1/library/tracks/{alice_track}")))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Bob cannot see or delete Alice's namespace entries.
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/namespaces/plugin:feature.tags/associations"))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    let bob_ns_list: Value = server
        .client
        .get(server.url("/api/v1/namespaces/plugin:feature.tags"))
        .bearer_auth(&bob)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(bob_ns_list["entries"], json!([]));
    assert_eq!(
        server
            .client
            .delete(server.url("/api/v1/namespaces/plugin:feature.tags/associations"))
            .bearer_auth(&bob)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Alice's data remains intact.
    let alice_lib: Value = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(alice_lib["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(alice_lib["playlists"].as_array().unwrap().len(), 1);
    server.stop().await;
}

#[tokio::test]
async fn optimistic_concurrency_etag_and_if_match_guards() {
    let directory = tempdir().unwrap();
    let db = directory.path().join("concurrency.sqlite3");
    let server = RunningServer::start_remote(&db).await;
    let alice = bearer("alice");

    // 1. Initial GET /library returns ETag "lib-1" and supports 304 Not Modified.
    let lib1 = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(lib1.status(), StatusCode::OK);
    assert_eq!(lib1.headers()["cache-control"], "no-store");
    let etag1 = lib1.headers()["etag"].to_str().unwrap().to_owned();
    assert_eq!(etag1, "\"lib-1\"");

    for inm in [etag1.as_str(), "W/\"lib-1\"", "*"] {
        let not_mod = server
            .client
            .get(server.url("/api/v1/library"))
            .bearer_auth(&alice)
            .header("if-none-match", inm)
            .send()
            .await
            .unwrap();
        assert_eq!(not_mod.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(not_mod.headers()["etag"], etag1.as_str());
        assert_eq!(not_mod.headers()["cache-control"], "no-store");
        assert!(not_mod.bytes().await.unwrap().is_empty());
    }

    // 2. Create two playlists and a track; ETag advances so old If-None-Match gets 200 OK.
    let t1 = "test-source:audio:t1";
    let t2 = "test-source:audio:t2";
    for (id, title) in [(t1, "One"), (t2, "Two")] {
        assert_eq!(
            server
                .client
                .put(server.url(&format!("/api/v1/library/tracks/{id}")))
                .bearer_auth(&alice)
                .json(&sample_track_payload(id, title, None))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
    let p1_res = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "First" }))
        .send()
        .await
        .unwrap();
    assert_eq!(p1_res.headers()["etag"], "\"1\"");
    let p1_id = p1_res.json::<Value>().await.unwrap()["playlist"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let p2_id = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "Second" }))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["playlist"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let lib_after = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .header("if-none-match", &etag1)
        .send()
        .await
        .unwrap();
    assert_eq!(lib_after.status(), StatusCode::OK);
    let current_lib_rev = lib_after.json::<Value>().await.unwrap()["revision"]
        .as_i64()
        .unwrap();
    assert!(current_lib_rev > 1);

    // 3. PATCH /playlists/{id} optimistic revision + nullable field clearing.
    let stale_patch = server
        .client
        .patch(server.url(&format!("/api/v1/playlists/{p1_id}")))
        .bearer_auth(&alice)
        .json(&json!({ "name": "Stale", "expectedRevision": 99 }))
        .send()
        .await
        .unwrap();
    assert_eq!(stale_patch.status(), StatusCode::CONFLICT);
    assert_eq!(
        stale_patch.json::<Value>().await.unwrap()["error"]["statusCode"],
        "AM-1003"
    );

    let patched = server
        .client
        .patch(server.url(&format!("/api/v1/playlists/{p1_id}")))
        .bearer_auth(&alice)
        .json(&json!({
            "name": "First Renamed",
            "description": "hello",
            "coverId": COVER_ID,
            "expectedRevision": 1
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(patched.status(), StatusCode::OK);
    assert_eq!(patched.headers()["etag"], "\"2\"");
    let patched_body: Value = patched.json().await.unwrap();
    assert_eq!(patched_body["playlist"]["revision"], 2);
    assert_eq!(patched_body["playlist"]["coverId"], COVER_ID);
    assert_eq!(patched_body["playlist"]["description"], "hello");

    // Clearing description & coverId via explicit null while keeping name unchanged.
    let cleared: Value = server
        .client
        .patch(server.url(&format!("/api/v1/playlists/{p1_id}")))
        .bearer_auth(&alice)
        .json(&json!({ "description": null, "coverId": null, "expectedRevision": 2 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cleared["playlist"]["revision"], 3);
    assert_eq!(cleared["playlist"]["name"], "First Renamed");
    assert!(cleared["playlist"].get("description").is_none());
    assert!(cleared["playlist"].get("coverId").is_none());

    // 4. PUT /playlists/{id}/tracks optimistic revision & ordering.
    let stale_tracks = server
        .client
        .put(server.url(&format!("/api/v1/playlists/{p1_id}/tracks")))
        .bearer_auth(&alice)
        .json(&json!({ "trackIds": [t1, t2], "expectedRevision": 2 }))
        .send()
        .await
        .unwrap();
    assert_eq!(stale_tracks.status(), StatusCode::CONFLICT);
    assert_eq!(
        stale_tracks.json::<Value>().await.unwrap()["error"]["code"],
        "conflict"
    );

    let updated_tracks: Value = server
        .client
        .put(server.url(&format!("/api/v1/playlists/{p1_id}/tracks")))
        .bearer_auth(&alice)
        .json(&json!({ "trackIds": [t2, t1], "expectedRevision": 3 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated_tracks["playlist"]["revision"], 4);
    assert_eq!(updated_tracks["playlist"]["trackIds"], json!([t2, t1]));

    // 5. PUT /playlists/order optimistic library revision.
    let lib_rev_before_order = updated_tracks["libraryRevision"].as_i64().unwrap();
    let stale_order = server
        .client
        .put(server.url("/api/v1/playlists/order"))
        .bearer_auth(&alice)
        .json(&json!({
            "playlistIds": [p2_id, p1_id],
            "expectedLibraryRevision": lib_rev_before_order - 1
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(stale_order.status(), StatusCode::CONFLICT);

    let ok_order: Value = server
        .client
        .put(server.url("/api/v1/playlists/order"))
        .bearer_auth(&alice)
        .json(&json!({
            "playlistIds": [p2_id],
            "expectedLibraryRevision": lib_rev_before_order
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    // Unlisted playlists preserve their relative order after the explicitly listed ones.
    assert_eq!(ok_order["playlistIds"], json!([p2_id, p1_id]));

    // 6. DELETE /playlists/{id} with If-Match guard.
    let stale_delete = server
        .client
        .delete(server.url(&format!("/api/v1/playlists/{p1_id}")))
        .bearer_auth(&alice)
        .header("if-match", "\"3\"")
        .send()
        .await
        .unwrap();
    assert_eq!(stale_delete.status(), StatusCode::CONFLICT);
    assert_eq!(
        server
            .client
            .delete(server.url(&format!("/api/v1/playlists/{p1_id}")))
            .bearer_auth(&alice)
            .header("if-match", "\"4\"")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // 7. Namespace optimistic concurrency (expectedRevision = 0 create-only, stale revision, If-Match delete).
    let ns_url = server.url("/api/v1/namespaces/shell/app-shell:v1");
    let created_ns = server
        .client
        .put(&ns_url)
        .bearer_auth(&alice)
        .json(&json!({ "value": { "schemaVersion": 1, "sidebar": "open" }, "expectedRevision": 0 }))
        .send()
        .await
        .unwrap();
    assert_eq!(created_ns.status(), StatusCode::OK);
    assert_eq!(created_ns.headers()["etag"], "\"1\"");

    // Second create-only write fails with 409 Conflict.
    assert_eq!(
        server
            .client
            .put(&ns_url)
            .bearer_auth(&alice)
            .json(&json!({ "value": { "schemaVersion": 1 }, "expectedRevision": 0 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let updated_ns: Value = server
        .client
        .put(&ns_url)
        .bearer_auth(&alice)
        .json(&json!({ "value": { "schemaVersion": 1, "sidebar": "collapsed" }, "expectedRevision": 1 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated_ns["revision"], 2);
    assert_eq!(
        server
            .client
            .delete(&ns_url)
            .bearer_auth(&alice)
            .header("if-match", "\"1\"")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        server
            .client
            .delete(&ns_url)
            .bearer_auth(&alice)
            .header("if-match", "\"2\"")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    server.stop().await;
}

#[tokio::test]
async fn tracks_custom_recipes_history_settings_and_restart_persistence() {
    let directory = tempdir().unwrap();
    let db = directory.path().join("full-library.sqlite3");
    let server = RunningServer::start_remote(&db).await;
    let alice = bearer("alice");

    // Reject unsafe metadata URLs (blob:, data:, credentials in URL) and mismatched path/body IDs.
    let mut bad_url = sample_track_payload("test-source:audio:bad", "Bad", None);
    bad_url["track"]["artworkUrl"] = json!("blob:https://example.test/123");
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/library/tracks/test-source:audio:bad"))
            .bearer_auth(&alice)
            .json(&bad_url)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    bad_url["track"]["artworkUrl"] = json!("https://user:pass@cdn.example.test/a.jpg");
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/library/tracks/test-source:audio:bad"))
            .bearer_auth(&alice)
            .json(&bad_url)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/library/tracks/test-source:audio:other"))
            .bearer_auth(&alice)
            .json(&sample_track_payload("test-source:audio:bad", "Bad", None))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    // Upsert 3 base tracks.
    let t1 = "test-source:audio:t1";
    let t2 = "test-source:audio:t2";
    let t3 = "test-source:audio:t3";
    for (id, title, fav) in [
        (t1, "Base One", Some(1000)),
        (t2, "Base Two", None),
        (t3, "Base Three", Some(2000)),
    ] {
        let res = server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{id}")))
            .bearer_auth(&alice)
            .json(&sample_track_payload(id, title, fav))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    // Publish custom tracks C1 -> [t1] and C2 -> [C1, t2]; reject cycle C1 -> [C2].
    let c1 = "local:custom:c1";
    let c2 = "local:custom:c2";
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{c1}")))
            .bearer_auth(&alice)
            .json(&custom_track_payload(c1, "Mashup 1", ALICE, "Alice", &[t1]))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{c2}")))
            .bearer_auth(&alice)
            .json(&custom_track_payload(
                c2,
                "Mashup 2",
                ALICE,
                "Alice",
                &[c1, t2]
            ))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/tracks/{c1}")))
            .bearer_auth(&alice)
            .json(&custom_track_payload(c1, "Cycle!", ALICE, "Alice", &[c2]))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    // Deleting a track referenced by a custom track returns 409 Conflict (AM-1003).
    let del_ref = server
        .client
        .delete(server.url(&format!("/api/v1/library/tracks/{t1}")))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap();
    assert_eq!(del_ref.status(), StatusCode::CONFLICT);
    assert_eq!(
        del_ref.json::<Value>().await.unwrap()["error"]["statusCode"],
        "AM-1003"
    );

    // Updating displayName propagates to owned custom tracks' creator & track.artists.
    let settings_res: Value = server
        .client
        .patch(server.url("/api/v1/library/settings"))
        .bearer_auth(&alice)
        .json(&json!({ "displayName": "  Alice　Producer  " }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(settings_res["profile"]["displayName"], "Alice Producer");

    // Write 3 history entries, shrink historyLimit to 2, verify immediate trim, then add a 4th and verify still 2.
    for (track_id, updated_at) in [(t1, 1000_i64), (t2, 2000_i64), (t3, 3000_i64)] {
        assert_eq!(
            server
                .client
                .put(server.url(&format!("/api/v1/library/history/{track_id}")))
                .bearer_auth(&alice)
                .json(&json!({
                    "startedAtMs": updated_at - 100,
                    "updatedAtMs": updated_at,
                    "positionMs": 500,
                    "durationMs": 180_000,
                    "completed": false,
                    "playCount": 1
                }))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        server
            .client
            .patch(server.url("/api/v1/library/settings"))
            .bearer_auth(&alice)
            .json(&json!({ "historyLimit": 2 }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/library/history/{c1}")))
            .bearer_auth(&alice)
            .json(&json!({
                "startedAtMs": 3900,
                "updatedAtMs": 4000,
                "positionMs": 1000,
                "durationMs": 1000,
                "completed": true,
                "completedAtMs": 4000,
                "playCount": 3,
                "customTrackVersion": 1
            }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Put a namespace entry and create a playlist with tracks.
    let pl: Value = server
        .client
        .post(server.url("/api/v1/playlists"))
        .bearer_auth(&alice)
        .json(&json!({ "name": "My Set" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let pl_id = pl["playlist"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        server
            .client
            .put(server.url(&format!("/api/v1/playlists/{pl_id}/tracks")))
            .bearer_auth(&alice)
            .json(&json!({ "trackIds": [c2, t3, t2] }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        server
            .client
            .put(server.url("/api/v1/namespaces/playback-queue/v1"))
            .bearer_auth(&alice)
            .json(&json!({ "value": { "schemaVersion": 1, "trackIds": [c2, t3] } }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Snapshot before restart.
    let before_restart: Value = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(before_restart["schemaVersion"], 6);
    assert_eq!(before_restart["profile"]["displayName"], "Alice Producer");
    assert_eq!(before_restart["settings"]["historyLimit"], 2);
    assert_eq!(before_restart["history"].as_array().unwrap().len(), 2);
    assert_eq!(before_restart["history"][0]["trackId"], c1);
    assert_eq!(before_restart["history"][1]["trackId"], t3);
    assert_eq!(
        before_restart["customTracks"][0]["creator"]["displayName"],
        "Alice Producer"
    );
    let c1_track = before_restart["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["track"]["id"] == c1)
        .unwrap();
    assert_eq!(c1_track["track"]["artists"][0]["name"], "Alice Producer");

    // Restart service and verify full persistence.
    server.stop().await;
    let restarted = RunningServer::start_remote(&db).await;
    let after_restart: Value = restarted
        .client
        .get(restarted.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_restart, before_restart);

    let ns_after: Value = restarted
        .client
        .get(restarted.url("/api/v1/namespaces/playback-queue/v1"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        ns_after["value"],
        json!({ "schemaVersion": 1, "trackIds": [c2, t3] })
    );

    // Clear history and delete c2 -> c1 -> t1 cleanly (cascade removes deleted track from playlists).
    let cleared: Value = restarted
        .client
        .delete(restarted.url("/api/v1/library/history"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cleared["cleared"], 2);

    assert_eq!(
        restarted
            .client
            .delete(restarted.url(&format!("/api/v1/library/tracks/{c2}")))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        restarted
            .client
            .delete(restarted.url(&format!("/api/v1/library/tracks/{c1}")))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        restarted
            .client
            .delete(restarted.url(&format!("/api/v1/library/tracks/{t1}")))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let pl_after: Value = restarted
        .client
        .get(restarted.url(&format!("/api/v1/playlists/{pl_id}")))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pl_after["playlist"]["trackIds"], json!([t3, t2]));

    restarted.stop().await;
}

#[tokio::test]
async fn one_time_library_import_is_atomic_and_disambiguates_playlist_names() {
    let directory = tempdir().unwrap();
    let db = directory.path().join("import.sqlite3");
    let server = RunningServer::start_remote(&db).await;
    let alice = bearer("alice");

    // Pre-existing server playlist with colliding name.
    assert_eq!(
        server
            .client
            .post(server.url("/api/v1/playlists"))
            .bearer_auth(&alice)
            .json(&json!({ "name": "Morning Mix" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CREATED
    );

    // 1. Invalid import (dangling track ref in playlist) rolls back completely with zero partial writes.
    let bad_import = server
        .client
        .post(server.url("/api/v1/library/import"))
        .bearer_auth(&alice)
        .json(&json!({
            "displayName": "Should Rollback",
            "tracks": [sample_track_payload("test-source:audio:imp-1", "Imp 1", Some(1000))],
            "playlists": [{
                "name": "Broken Playlist",
                "trackIds": ["test-source:audio:does-not-exist"]
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_import.status(), StatusCode::BAD_REQUEST);

    let after_bad: Value = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_bad["tracks"], json!([]));
    assert_eq!(after_bad["playlists"].as_array().unwrap().len(), 1);
    assert_eq!(after_bad["profile"]["displayName"], "本地用户");

    // 2. Valid atomic import merges tracks, custom tracks, disambiguated playlist, history, and settings.
    let good_import = server
        .client
        .post(server.url("/api/v1/library/import"))
        .bearer_auth(&alice)
        .json(&json!({
            "displayName": "Imported User",
            "settings": { "historyLimit": 250 },
            "tracks": [
                sample_track_payload("test-source:audio:imp-1", "Imp 1", Some(1000)),
                {
                    "track": {
                        "id": "local:custom:imp-c1",
                        "title": "Imp Custom",
                        "artists": [{ "id": ALICE, "name": "Imported User" }],
                        "durationMs": 1000,
                        "source": { "pluginId": "local-custom", "mediaKind": "custom", "resourceId": "imp-r1" }
                    },
                    "favoritedAtMs": 1500
                }
            ],
            "customTracks": [{
                "trackId": "local:custom:imp-c1",
                "version": 1,
                "recipe": [{ "sourceTrackId": "test-source:audio:imp-1", "startMs": 0, "endMs": 1000 }],
                "creator": { "id": ALICE, "displayName": "Imported User" },
                "sourceCredits": [],
                "createdAtMs": 1500
            }],
            "playlists": [{
                "name": "  ｍorning　mix ",
                "description": "Imported copy",
                "trackIds": ["test-source:audio:imp-1", "local:custom:imp-c1"]
            }],
            "history": [{
                "trackId": "test-source:audio:imp-1",
                "startedAtMs": 2000,
                "updatedAtMs": 2500,
                "positionMs": 500,
                "completed": false,
                "playCount": 2
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(good_import.status(), StatusCode::OK);
    let import_body: Value = good_import.json().await.unwrap();
    assert_eq!(
        import_body["imported"],
        json!({ "tracks": 2, "customTracks": 1, "playlists": 1, "history": 1 })
    );

    let snapshot: Value = server
        .client
        .get(server.url("/api/v1/library"))
        .bearer_auth(&alice)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(snapshot["profile"]["displayName"], "Imported User");
    assert_eq!(snapshot["settings"]["historyLimit"], 250);
    assert_eq!(snapshot["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(snapshot["customTracks"].as_array().unwrap().len(), 1);
    assert_eq!(snapshot["history"].as_array().unwrap().len(), 1);
    let names: Vec<&str> = snapshot["playlists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Morning Mix", "morning mix (2)"]);

    server.stop().await;
}

#[tokio::test]
async fn stage2_routes_enforce_allow_headers_and_reject_query_strings() {
    let directory = tempdir().unwrap();
    let db = directory.path().join("routes.sqlite3");
    let server = RunningServer::start_remote(&db).await;
    let alice = bearer("alice");

    let cases = [
        (reqwest::Method::POST, "/api/v1/library", "GET"),
        (
            reqwest::Method::GET,
            "/api/v1/library/tracks/t1",
            "PUT, DELETE",
        ),
        (reqwest::Method::GET, "/api/v1/library/import", "POST"),
        (reqwest::Method::GET, "/api/v1/library/history", "DELETE"),
        (reqwest::Method::GET, "/api/v1/library/history/t1", "PUT"),
        (reqwest::Method::GET, "/api/v1/library/settings", "PATCH"),
        (reqwest::Method::GET, "/api/v1/playlists/order", "PUT"),
        (
            reqwest::Method::POST,
            "/api/v1/playlists/playlist:1",
            "GET, PATCH, DELETE",
        ),
        (
            reqwest::Method::GET,
            "/api/v1/playlists/playlist:1/tracks",
            "PUT",
        ),
        (reqwest::Method::POST, "/api/v1/namespaces/shell", "GET"),
        (
            reqwest::Method::POST,
            "/api/v1/namespaces/shell/key",
            "GET, PUT, DELETE",
        ),
    ];
    for (method, path, expected_allow) in cases {
        let res = server
            .client
            .request(method, server.url(path))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED, "{path}");
        assert_eq!(res.headers()["allow"], expected_allow, "{path}");
        assert_eq!(res.headers()["cache-control"], "no-store", "{path}");
    }

    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/library?foo=bar"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .client
            .get(server.url("/api/v1/namespaces/shell?foo=bar"))
            .bearer_auth(&alice)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    server.stop().await;
}
