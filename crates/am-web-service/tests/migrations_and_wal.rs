use std::{
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

use am_web_service::{
    IdentityResolver, SqliteStore, inspect_local_playlists, local_workbench_router, playlist_router,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode};
use rsa::{Generate, PrivateKey};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot};

const ISSUER: &str = "https://identity.example.test";
const AUDIENCE: &str = "any-music-web";
const ALICE: &str = "local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee";
const BOB: &str = "local-user:bbbbbbbb-cccc-4ddd-aeee-ffffffffffff";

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
        { "subject": "alice", "localUserId": ALICE, "permissions": ["playlists:read", "playlists:create"] },
        { "subject": "bob", "localUserId": BOB, "permissions": ["playlists:read", "playlists:create"] },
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

fn has_sqlite_sidecars(path: &Path) -> bool {
    ["-journal", "-wal", "-shm"].iter().any(|suffix| {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        Path::new(&sidecar).exists()
    })
}

#[test]
fn fresh_v2_bootstrap_creates_schema_wal_and_enforces_constraints() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fresh.sqlite3");

    {
        let store = SqliteStore::open(&path).unwrap();
        assert_eq!(store.schema_version(), 4);
        // Second open on the same file must be rejected by the exclusive process lock.
        assert!(SqliteStore::open(&path).is_err());
    }

    // Drop must checkpoint WAL and leave zero SQLite sidecars.
    assert!(!has_sqlite_sidecars(&path));

    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    let app_id: i64 = db
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    let user_version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let journal_mode: String = db
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(app_id, 0x414d5750);
    assert_eq!(user_version, 4);
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

    let migrations: Vec<(i64, String)> = db
        .prepare("SELECT version, name FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        migrations,
        vec![
            (1, "0001_v1_baseline".to_owned()),
            (2, "0002_library_v2".to_owned()),
            (3, "0003_playlist_covers_v3".to_owned()),
            (4, "0004_source_accounts_v4".to_owned()),
        ]
    );

    // Seed two users and verify DB-level UNIQUE(owner_id, name_normalized) and composite FKs.
    for owner in [ALICE, BOB] {
        db.execute(
            "INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
             VALUES (?1, '', 1, 500, 1000, 1000)",
            [owner],
        )
        .unwrap();
    }
    db.execute(
        "INSERT INTO playlists (owner_id, id, sort_order, name, name_normalized, revision, created_at_ms, updated_at_ms)
         VALUES (?1, 'playlist:a1', 0, 'Mix', 'mix', 1, 1000, 1000)",
        [ALICE],
    )
    .unwrap();
    // Duplicate normalized name for the same owner is rejected at the DB layer.
    assert!(
        db.execute(
            "INSERT INTO playlists (owner_id, id, sort_order, name, name_normalized, revision, created_at_ms, updated_at_ms)
             VALUES (?1, 'playlist:a2', 1, 'MIX', 'mix', 1, 1001, 1001)",
            [ALICE],
        )
        .is_err()
    );
    // Same normalized name for a different owner is allowed.
    db.execute(
        "INSERT INTO playlists (owner_id, id, sort_order, name, name_normalized, revision, created_at_ms, updated_at_ms)
         VALUES (?1, 'playlist:b1', 0, 'Mix', 'mix', 1, 1000, 1000)",
        [BOB],
    )
    .unwrap();

    // Composite FK rejects cross-tenant track references in playlist_tracks.
    db.execute(
        "INSERT INTO tracks (owner_id, track_id, plugin_id, media_kind, resource_id, title, added_at_ms, updated_at_ms)
         VALUES (?1, 'track:bob-1', 'test-source', 'audio', 'res:1', 'Song', 1000, 1000)",
        [BOB],
    )
    .unwrap();
    assert!(
        db.execute(
            "INSERT INTO playlist_tracks (owner_id, playlist_id, track_id, position, added_at_ms)
             VALUES (?1, 'playlist:a1', 'track:bob-1', 0, 1000)",
            [ALICE],
        )
        .is_err()
    );
}

#[tokio::test]
async fn migrates_v1_losslessly_and_rejects_corrupt_duplicates_without_data_loss() {
    let directory = tempdir().unwrap();

    // 1. Valid v1 database with multiple owners and ordering.
    let v1_path = directory.path().join("legacy-valid.sqlite3");
    {
        let db = Connection::open(&v1_path).unwrap();
        db.execute_batch(
            "CREATE TABLE playlists (
                sequence INTEGER PRIMARY KEY,
                owner TEXT NOT NULL,
                id TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                description TEXT,
                created_at_ms INTEGER NOT NULL
            ) STRICT;
            CREATE INDEX playlists_owner ON playlists (owner, sequence);
            PRAGMA application_id = 0x414d5750;
            PRAGMA user_version = 1;",
        )
        .unwrap();
        db.execute(
            "INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ALICE, "playlist:a1", "Morning Mix", Some("first"), 1000_i64],
        )
        .unwrap();
        db.execute(
            "INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![BOB, "playlist:b1", "Morning Mix", None::<String>, 1005_i64],
        )
        .unwrap();
        db.execute(
            "INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ALICE, "playlist:a2", "Night Drive", None::<String>, 1010_i64],
        )
        .unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let app = playlist_router(identity(), SqliteStore::open(&v1_path).unwrap());
    let server = tokio::spawn(async move {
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
    let alice_list: Value = client
        .get(format!("http://{addr}/api/v1/playlists"))
        .bearer_auth(bearer("alice"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        alice_list,
        json!({
            "playlists": [
                { "id": "playlist:a1", "name": "Morning Mix", "description": "first", "createdAtMs": 1000 },
                { "id": "playlist:a2", "name": "Night Drive", "createdAtMs": 1010 }
            ],
            "canCreate": true
        })
    );
    // Attempting to create a case-insensitive duplicate of migrated playlist fails with 400.
    let dup = client
        .post(format!("http://{addr}/api/v1/playlists"))
        .bearer_auth(bearer("alice"))
        .json(&json!({ "name": "  ｍorning　mix " }))
        .send()
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::BAD_REQUEST);

    shutdown_tx.send(()).unwrap();
    server.await.unwrap();

    // After graceful shutdown, WAL is truncated cleanly and schema is v4.
    assert!(!has_sqlite_sidecars(&v1_path));
    let db = Connection::open(&v1_path).unwrap();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);
    let user_count: i64 = db
        .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))
        .unwrap();
    assert_eq!(user_count, 2);

    // 2. Corrupt v1 database with duplicate normalized names under the same owner must fail closed.
    let corrupt_path = directory.path().join("legacy-corrupt.sqlite3");
    {
        let db = Connection::open(&corrupt_path).unwrap();
        db.execute_batch(
            "CREATE TABLE playlists (
                sequence INTEGER PRIMARY KEY,
                owner TEXT NOT NULL,
                id TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                description TEXT,
                created_at_ms INTEGER NOT NULL
            ) STRICT;
            CREATE INDEX playlists_owner ON playlists (owner, sequence);
            PRAGMA application_id = 0x414d5750;
            PRAGMA user_version = 1;",
        )
        .unwrap();
        db.execute(
            "INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?1, 'p1', 'Morning Mix', NULL, 1000)",
            [ALICE],
        )
        .unwrap();
        db.execute(
            "INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?1, 'p2', 'morning  mix', NULL, 1001)",
            [ALICE],
        )
        .unwrap();
    }
    assert!(SqliteStore::open(&corrupt_path).is_err());
    let db = Connection::open(&corrupt_path).unwrap();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let count: i64 = db
        .query_row("SELECT COUNT(*) FROM playlists", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    assert_eq!(count, 2);
}

#[tokio::test]
async fn wal_read_pool_serves_reads_while_writer_is_stalled_and_checkpoints_on_shutdown() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("concurrent.sqlite3");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let app = playlist_router(identity(), SqliteStore::open(&path).unwrap());
    let server = tokio::spawn(async move {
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
    let alice = bearer("alice");
    let playlists_url = format!("http://{addr}/api/v1/playlists");
    let health_url = format!("http://{addr}/api/v1/health");

    // Seed one playlist first.
    let seed = client
        .post(&playlists_url)
        .bearer_auth(&alice)
        .json(&json!({ "name": "Seeded" }))
        .send()
        .await
        .unwrap();
    assert_eq!(seed.status(), StatusCode::CREATED);

    // Hold a SQLite write lock from an external connection for 450ms.
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        blocker.execute_batch("ROLLBACK;").unwrap();
    });

    // Fire a write (which waits for the blocker) alongside multiple concurrent reads.
    let write_client = client.clone();
    let write_url = playlists_url.clone();
    let write_token = alice.clone();
    let write_task = tokio::spawn(async move {
        write_client
            .post(&write_url)
            .bearer_auth(&write_token)
            .json(&json!({ "name": "After Stall" }))
            .send()
            .await
            .unwrap()
    });

    // Give the write task a moment to enter the write lock wait.
    tokio::time::sleep(Duration::from_millis(40)).await;

    // Concurrent reads through the WAL read pool must complete quickly without waiting 450ms.
    let read_start = Instant::now();
    let (r1, r2, r3, h1) = tokio::join!(
        client.get(&playlists_url).bearer_auth(&alice).send(),
        client.get(&playlists_url).bearer_auth(&alice).send(),
        client.get(&playlists_url).bearer_auth(&alice).send(),
        client.get(&health_url).send(),
    );
    let read_elapsed = read_start.elapsed();
    for response in [r1, r2, r3, h1] {
        assert_eq!(response.unwrap().status(), StatusCode::OK);
    }
    assert!(
        read_elapsed < Duration::from_millis(350),
        "WAL reads unexpectedly waited on blocked writer: {read_elapsed:?}"
    );

    let write_response = write_task.await.unwrap();
    release.join().unwrap();
    assert_eq!(write_response.status(), StatusCode::CREATED);

    // Graceful shutdown checkpoints WAL so offline preflight passes cleanly.
    shutdown_tx.send(()).unwrap();
    server.await.unwrap();
    assert!(!has_sqlite_sidecars(&path));
    let report = serde_json::to_value(inspect_local_playlists(&path)).unwrap();
    assert_eq!(report["schemaVersion"], 4);
    assert_eq!(report["counts"]["playlists"], 2);
}

#[tokio::test]
async fn health_and_method_allow_headers_follow_route_contracts() {
    let directory = tempdir().unwrap();
    let remote_db = directory.path().join("remote.sqlite3");
    let local_db = directory.path().join("local.sqlite3");
    let dist = directory.path().join("dist");
    std::fs::create_dir(&dist).unwrap();
    std::fs::write(dist.join("remote.html"), "local").unwrap();

    // Remote mode
    let remote_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let remote_addr = remote_listener.local_addr().unwrap();
    let (r_tx, r_rx) = oneshot::channel::<()>();
    let remote_app = playlist_router(identity(), SqliteStore::open(&remote_db).unwrap());
    let remote_server = tokio::spawn(async move {
        axum::serve(remote_listener, remote_app)
            .with_graceful_shutdown(async {
                let _ = r_rx.await;
            })
            .await
            .unwrap();
    });

    // Local mode
    let local_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_port = local_listener.local_addr().unwrap().port();
    let (l_tx, l_rx) = oneshot::channel::<()>();
    let local_app =
        local_workbench_router(local_port, &dist, SqliteStore::open(&local_db).unwrap());
    let local_server = tokio::spawn(async move {
        axum::serve(local_listener, local_app)
            .with_graceful_shutdown(async {
                let _ = l_rx.await;
            })
            .await
            .unwrap();
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();

    // Remote /api/v1/health does not require Bearer auth and exposes no private data.
    let remote_health = client
        .get(format!("http://{remote_addr}/api/v1/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(remote_health.status(), StatusCode::OK);
    assert_eq!(remote_health.headers()["cache-control"], "no-store");
    assert_eq!(remote_health.headers()["x-content-type-options"], "nosniff");
    assert_eq!(
        remote_health.json::<Value>().await.unwrap(),
        json!({ "status": "ok", "mode": "remote-service", "schemaVersion": 4 })
    );

    // Unsupported methods carry exact per-route Allow headers and structured AppErrorState.
    let health_post = client
        .post(format!("http://{remote_addr}/api/v1/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health_post.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(health_post.headers()["allow"], "GET");
    assert_eq!(
        health_post.json::<Value>().await.unwrap()["error"]["code"],
        "unsupported-operation"
    );

    let playlists_delete = client
        .delete(format!("http://{remote_addr}/api/v1/playlists"))
        .send()
        .await
        .unwrap();
    assert_eq!(playlists_delete.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(playlists_delete.headers()["allow"], "GET, POST");

    // Query strings are rejected with 404.
    assert_eq!(
        client
            .get(format!("http://{remote_addr}/api/v1/health?probe=1"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Local /api/v1/health reports local-service mode and enforces Host/X-Frame-Options.
    let local_health = client
        .get(format!("http://127.0.0.1:{local_port}/api/v1/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(local_health.status(), StatusCode::OK);
    assert_eq!(local_health.headers()["x-frame-options"], "DENY");
    assert_eq!(
        local_health.json::<Value>().await.unwrap(),
        json!({ "status": "ok", "mode": "local-service", "schemaVersion": 4 })
    );

    let bad_host = client
        .get(format!("http://127.0.0.1:{local_port}/api/v1/health"))
        .header("host", "evil.example.test")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

    r_tx.send(()).unwrap();
    l_tx.send(()).unwrap();
    remote_server.await.unwrap();
    local_server.await.unwrap();
}

#[test]
fn migrates_v2_to_v3_losslessly_and_adds_playlist_covers_table() {
    let directory = tempdir().unwrap();
    let v2_path = directory.path().join("legacy-v2.sqlite3");

    // Seed a genuine v2 database by bootstrapping v3, then rolling back only the v3 table/version
    // so we test the exact v2 -> v3 upgrade path and preflight compatibility.
    {
        drop(SqliteStore::open(&v2_path).unwrap());
        let db = Connection::open(&v2_path).unwrap();
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
             VALUES ('web-local', 'Tester', 3, 500, 1000, 1000);
             INSERT INTO playlists (owner_id, id, sort_order, name, name_normalized, revision, created_at_ms, updated_at_ms)
             VALUES ('web-local', 'playlist:keep-1', 0, 'V2 Playlist', 'v2 playlist', 1, 1000, 1000);
             DROP TABLE source_account_credentials;
             DROP TABLE source_accounts;
             DROP TABLE playlist_covers;
             DELETE FROM schema_migrations WHERE version IN (3, 4);
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }

    // Offline preflight must recognize v2 cleanly before upgrade.
    let before = serde_json::to_value(inspect_local_playlists(&v2_path)).unwrap();
    assert_eq!(before["status"], "checked");
    assert_eq!(before["schemaVersion"], 2);
    assert_eq!(before["counts"]["playlists"], 1);

    // Opening with SqliteStore upgrades v2 -> v3 -> v4 losslessly and checkpoints cleanly on drop.
    {
        let store = SqliteStore::open(&v2_path).unwrap();
        assert_eq!(store.schema_version(), 4);
    }
    assert!(!has_sqlite_sidecars(&v2_path));

    let after = serde_json::to_value(inspect_local_playlists(&v2_path)).unwrap();
    assert_eq!(after["status"], "checked");
    assert_eq!(after["schemaVersion"], 4);
    assert_eq!(after["counts"]["playlists"], 1);

    let db = Connection::open(&v2_path).unwrap();
    let playlist_name: String = db
        .query_row(
            "SELECT name FROM playlists WHERE owner_id = 'web-local' AND id = 'playlist:keep-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(playlist_name, "V2 Playlist");
}
