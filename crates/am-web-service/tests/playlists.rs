use std::{path::Path, sync::OnceLock, time::Duration};

use am_web_service::{IdentityResolver, PlaylistStore, local_workbench_router, playlist_router};
use axum::Router;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode};
use rsa::{Generate, PrivateKey};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, task::JoinHandle};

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

fn bindings() -> Value {
    json!([
        { "subject": "alice", "localUserId": ALICE, "permissions": ["playlists:read", "playlists:create"] },
        { "subject": "bob", "localUserId": BOB, "permissions": ["playlists:read", "playlists:create"] },
        { "subject": "reader", "localUserId": ALICE, "permissions": ["playlists:read"] }
    ])
}

fn identity(bindings: Value) -> Result<IdentityResolver, &'static str> {
    IdentityResolver::new(
        ISSUER,
        AUDIENCE,
        keys().0.as_bytes(),
        &bindings.to_string().into_bytes(),
    )
}

fn claims(subject: &str) -> Value {
    let now = get_current_timestamp();
    json!({ "iss": ISSUER, "aud": AUDIENCE, "sub": subject, "iat": now, "exp": now + 120,
        "localUserId": ALICE, "permissions": ["playlists:create"] })
}

fn token(typ: &str, claims: &Value, key: &EncodingKey) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.typ = Some(typ.to_owned());
    encode(&header, claims, key).unwrap()
}

fn bearer(subject: &str) -> String {
    token("at+jwt", &claims(subject), &keys().1)
}

struct TestService {
    url: String,
    client: Client,
    server: JoinHandle<()>,
}

impl TestService {
    async fn start(path: &Path) -> Self {
        let app = playlist_router(
            identity(bindings()).unwrap(),
            PlaylistStore::open(path).unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        Self::spawn(listener, app)
    }

    async fn start_local(path: &Path, dist: &Path) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = local_workbench_router(port, dist, PlaylistStore::open(path).unwrap());
        Self::spawn(listener, app)
    }

    fn spawn(listener: TcpListener, app: Router) -> Self {
        let url = format!("http://{}/api/v1/playlists", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        Self {
            url,
            client,
            server,
        }
    }

    async fn list(&self, token: &str) -> reqwest::Response {
        self.client
            .get(&self.url)
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
    }

    async fn create(&self, token: &str, input: Value) -> reqwest::Response {
        self.client
            .post(&self.url)
            .bearer_auth(token)
            .json(&input)
            .send()
            .await
            .unwrap()
    }

    async fn stop(self) {
        self.server.abort();
        assert!(self.server.await.unwrap_err().is_cancelled());
    }
}

#[tokio::test]
async fn loopback_workbench_persists_playlists_and_requires_same_origin() {
    let directory = tempdir().unwrap();
    let database = directory.path().join("playlists.sqlite3");
    let dist = directory.path().join("dist");
    std::fs::create_dir(&dist).unwrap();
    std::fs::write(dist.join("index.html"), "Unified Classic workbench").unwrap();
    std::fs::write(dist.join("remote.html"), "Legacy redirect page").unwrap();
    let service = TestService::start_local(&database, &dist).await;
    let origin = service.url.trim_end_matches("/api/v1/playlists");

    let page = service.client.get(origin).send().await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()["x-frame-options"], "DENY");
    assert_eq!(page.text().await.unwrap(), "Unified Classic workbench");

    for legacy in ["/local-playlists.html", "/remote.html"] {
        let guide = service
            .client
            .get(format!("{origin}{legacy}"))
            .send()
            .await
            .unwrap();
        assert_eq!(guide.status(), StatusCode::OK);
        assert_eq!(guide.text().await.unwrap(), "Legacy redirect page");
    }

    let create = |service: &TestService| {
        service
            .client
            .post(&service.url)
            .json(&json!({ "name": "P-LOCAL" }))
    };
    for site in ["cross-site", "none"] {
        let denied = create(&service)
            .header("sec-fetch-site", site)
            .send()
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    }
    let denied = create(&service)
        .header("host", "example.test")
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let created = create(&service)
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let playlist = created.json::<Value>().await.unwrap()["playlist"].clone();
    service.stop().await;

    let service = TestService::start_local(&database, &dist).await;
    let read = service
        .client
        .get(&service.url)
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(
        read.json::<Value>().await.unwrap(),
        json!({ "playlists": [playlist], "canCreate": true })
    );
    service.stop().await;
}

#[tokio::test]
async fn verified_bearer_maps_the_exact_subject() {
    let service = TestService::start(Path::new(":memory:")).await;
    let mut invalid = vec![token("JWT", &claims("alice"), &keys().1)];
    for (claim, value) in [
        ("iss", json!("https://other.example.test")),
        ("aud", json!("another-audience")),
        ("iat", json!(get_current_timestamp() - 601)),
        ("nbf", json!(get_current_timestamp() + 120)),
        ("exp", json!(1)),
    ] {
        let mut altered = claims("alice");
        altered[claim] = value;
        invalid.push(token("at+jwt", &altered, &keys().1));
    }
    let other_key = PrivateKey::generate().to_pkcs8_pem(LineEnding::LF).unwrap();
    invalid.push(token(
        "at+jwt",
        &claims("alice"),
        &EncodingKey::from_rsa_pem(other_key.as_bytes()).unwrap(),
    ));
    invalid.push(String::new());
    for invalid in invalid {
        let rejected = service.list(&invalid).await;
        assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(rejected.headers()["www-authenticate"], "Bearer");
    }
    assert_eq!(
        service.list(&bearer("ALICE")).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        service.list(&bearer("alice")).await.status(),
        StatusCode::OK
    );
    let duplicates = bindings()[0].clone();
    assert!(matches!(
        identity(json!([duplicates, duplicates])),
        Err("Invalid or duplicate subject binding.")
    ));
    service.stop().await;
}

#[tokio::test]
async fn owned_operations_commit_once_and_restore_after_restart() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("service.sqlite3");
    let service = TestService::start(&path).await;
    let alice = bearer("alice");
    let bob = bearer("bob");
    let reader = bearer("reader");

    let (first, second) = tokio::join!(
        service.create(
            &alice,
            json!({ "name": " Ｍorning　Mix ", "description": "　测试　" })
        ),
        service.create(&alice, json!({ "name": "morning mix" }))
    );
    let (created, duplicate) = if first.status() == StatusCode::CREATED {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(created.status(), StatusCode::CREATED);
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    let created: Value = created.json().await.unwrap();
    let playlist = &created["playlist"];
    let name = playlist["name"].as_str().unwrap();
    assert_eq!(name.to_lowercase(), "morning mix");
    assert!(playlist["createdAtMs"].is_u64());
    let other = service.list(&bob).await;
    assert_eq!(other.headers()["cache-control"], "no-store");
    assert_eq!(
        other.json::<Value>().await.unwrap(),
        json!({ "playlists": [], "canCreate": true })
    );
    assert_eq!(
        service.create(&bob, json!({ "name": name })).await.status(),
        StatusCode::CREATED
    );
    assert_eq!(
        service
            .create(&bob, json!({ "name": "injected", "localUserId": ALICE }))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        service
            .create(&bob, json!({ "name": "x".repeat(5000) }))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        service
            .create(&reader, json!({ "name": "read only" }))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        service.list(&reader).await.json::<Value>().await.unwrap(),
        json!({ "playlists": [playlist], "canCreate": false })
    );
    service.stop().await;

    let restarted = TestService::start(&path).await;
    let mine = restarted.list(&alice).await.json::<Value>().await.unwrap();
    let other = restarted.list(&bob).await.json::<Value>().await.unwrap();
    assert_eq!(mine["playlists"], json!([playlist]));
    assert_eq!(other["playlists"].as_array().unwrap().len(), 1);
    assert_ne!(mine["playlists"][0]["id"], other["playlists"][0]["id"]);
    restarted.stop().await;
}

#[tokio::test]
async fn opens_existing_v1_data_and_rejects_foreign_schema() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("previous.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE playlists (
                sequence INTEGER PRIMARY KEY, owner TEXT NOT NULL, id TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL, description TEXT, created_at_ms INTEGER NOT NULL
            ) STRICT;
            CREATE INDEX playlists_owner ON playlists (owner, sequence);
            PRAGMA application_id = 0x414d5750;
            PRAGMA user_version = 1;",
        )
        .unwrap();
        db.execute("INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?, 'playlist:previous', 'Previous', NULL, 1000)", [ALICE]).unwrap();
    }
    let service = TestService::start(&path).await;
    assert_eq!(
        service
            .list(&bearer("alice"))
            .await
            .json::<Value>()
            .await
            .unwrap(),
        json!({ "playlists": [{ "id": "playlist:previous", "name": "Previous", "createdAtMs": 1000 }], "canCreate": true })
    );
    service.stop().await;

    let foreign = directory.path().join("foreign.sqlite3");
    let db = Connection::open(&foreign).unwrap();
    db.execute_batch(
        "CREATE TABLE unrelated (value TEXT); INSERT INTO unrelated VALUES ('preserved');",
    )
    .unwrap();
    assert!(PlaylistStore::open(&foreign).is_err());
    assert_eq!(
        db.query_row("SELECT value FROM unrelated", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        "preserved"
    );
}

#[tokio::test]
async fn concurrent_duplicate_writes_wait_past_brief_sqlite_stall() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("contended.sqlite3");
    let service = TestService::start(&path).await;
    let alice = bearer("alice");

    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(350));
        blocker.execute_batch("ROLLBACK;").unwrap();
    });

    let (first, second) = tokio::join!(
        service.create(&alice, json!({ "name": "Stalled Mix" })),
        service.create(&alice, json!({ "name": "stalled mix" })),
    );
    release.join().unwrap();

    let (created, duplicate) = if first.status() == StatusCode::CREATED {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(created.status(), StatusCode::CREATED);
    assert_eq!(duplicate.status(), StatusCode::BAD_REQUEST);
    let saved = service.list(&alice).await.json::<Value>().await.unwrap();
    assert_eq!(saved["playlists"].as_array().unwrap().len(), 1);
    service.stop().await;
}
