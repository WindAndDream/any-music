use std::{collections::BTreeMap, fs, path::Path, process::Command};

use am_web_service::PlaylistStore;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tempfile::tempdir;

fn snapshot(directory: &Path) -> BTreeMap<std::ffi::OsString, Vec<u8>> {
    fs::read_dir(directory)
        .unwrap()
        .map(|file| {
            let file = file.unwrap();
            (file.file_name(), fs::read(file.path()).unwrap())
        })
        .collect()
}

fn preflight(path: &Path) -> Value {
    let directory = path.parent().unwrap();
    let before = snapshot(directory);
    let report = Command::new(env!("CARGO_BIN_EXE_am-web-service"))
        .arg("--preflight")
        .arg(path)
        .env("AM_WEB_PORT", "not-required")
        .output()
        .unwrap();
    assert!(report.status.success() && report.stderr.is_empty());
    assert!(before == snapshot(directory));
    let text = std::str::from_utf8(&report.stdout).unwrap();
    for private in [
        "fixture",
        "OWNER-B",
        "TITLE-A",
        "DESCRIPTION-A",
        "PLAYLIST-A",
        "web-local",
    ] {
        assert!(!text.contains(private));
    }
    serde_json::from_str(text).unwrap()
}

fn initialize_v2(path: &Path) {
    drop(PlaylistStore::open(path).unwrap());
}

fn initialize_v1(path: &Path) {
    let db = Connection::open(path).unwrap();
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
}

fn insert_v1_summary(db: &Connection, owner: &str, id: &str) {
    db.execute(
        "INSERT INTO playlists (owner, id, name, description, created_at_ms)
             VALUES (?1, ?2, 'TITLE-A', 'DESCRIPTION-A', 123)",
        params![owner, id],
    )
    .unwrap();
}

fn add_v1_summary(path: &Path, owner: &str, id: &str) {
    insert_v1_summary(&Connection::open(path).unwrap(), owner, id);
}

fn insert_v2_summary(db: &Connection, owner: &str, id: &str, sort_order: i64, name: &str) {
    db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    db.execute(
        "INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
         VALUES (?1, '', 1, 500, 123, 123)
         ON CONFLICT (id) DO NOTHING",
        [owner],
    )
    .unwrap();
    db.execute(
        "INSERT INTO playlists (
            owner_id, id, sort_order, name, name_normalized,
            description, cover_ref, revision, created_at_ms, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, 'DESCRIPTION-A', NULL, 1, 123, 123)",
        params![owner, id, sort_order, name, name.to_lowercase()],
    )
    .unwrap();
}

fn add_v2_summary(path: &Path, owner: &str, id: &str, sort_order: i64, name: &str) {
    insert_v2_summary(
        &Connection::open(path).unwrap(),
        owner,
        id,
        sort_order,
        name,
    );
}

fn has_sqlite_sidecars(path: &Path) -> bool {
    ["-journal", "-wal", "-shm"].iter().any(|suffix| {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        Path::new(&sidecar).exists()
    })
}

#[test]
fn preflight_neither_creates_missing_files_nor_changes_empty_or_owned_data() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture #1.sqlite3");
    let absent = preflight(&path);
    assert_eq!(absent["source"], "sqlite-playlists");
    assert_eq!(absent["status"], "absent");

    initialize_v2(&path);
    assert!(!has_sqlite_sidecars(&path));
    let empty = preflight(&path);
    assert_eq!(empty["status"], "empty");
    assert_eq!(empty["schemaVersion"], 3);
    assert_eq!(empty["counts"]["playlists"], 0);

    add_v2_summary(&path, "web-local", "PLAYLIST-A", 0, "TITLE-A");
    let checked = preflight(&path);
    assert_eq!(checked["status"], "checked");
    assert_eq!(checked["schemaVersion"], 3);
    assert_eq!(
        checked["counts"],
        json!({ "playlists": 1, "installationOwned": 1, "unassigned": 0, "otherOwner": 0 })
    );
}

#[test]
fn preflight_distinguishes_missing_assignment_from_conflicting_owners_in_v1_and_v2() {
    let directory = tempdir().unwrap();
    let v1_path = directory.path().join("fixture-v1.sqlite3");
    initialize_v1(&v1_path);
    add_v1_summary(&v1_path, " \t", "PLAYLIST-A");

    let report = preflight(&v1_path);
    assert_eq!(report["status"], "needs-confirmation");
    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(report["issues"]["owner-unassigned"], 1);

    add_v1_summary(&v1_path, "web-local", "PLAYLIST-B");
    add_v1_summary(&v1_path, "OWNER-B", "PLAYLIST-C");
    let report = preflight(&v1_path);
    assert_eq!(report["status"], "blocked");
    assert_eq!(report["schemaVersion"], 1);
    assert_eq!(report["issues"]["owner-conflict"], 1);
    assert_eq!(
        report["counts"],
        json!({ "playlists": 3, "installationOwned": 1, "unassigned": 1, "otherOwner": 1 })
    );

    let v2_path = directory.path().join("fixture-v2.sqlite3");
    initialize_v2(&v2_path);
    add_v2_summary(&v2_path, "web-local", "PLAYLIST-B", 0, "TITLE-A");
    add_v2_summary(&v2_path, "OWNER-B", "PLAYLIST-C", 0, "TITLE-A");
    let report = preflight(&v2_path);
    assert_eq!(report["status"], "blocked");
    assert_eq!(report["schemaVersion"], 3);
    assert_eq!(report["issues"]["owner-conflict"], 1);
    assert_eq!(
        report["counts"],
        json!({ "playlists": 2, "installationOwned": 1, "unassigned": 0, "otherOwner": 1 })
    );
}

#[test]
fn preflight_blocks_corrupt_structures_unknown_versions_and_journal_sidecars() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture.sqlite3");
    fs::write(&path, b"not a SQLite database").unwrap();
    assert_eq!(preflight(&path)["issues"]["invalid-structure"], 1);
    fs::remove_file(&path).unwrap();

    initialize_v2(&path);
    {
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", 4).unwrap();
    }
    assert_eq!(preflight(&path)["issues"]["unsupported-schema"], 1);
    {
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", 3).unwrap();
    }

    let journal = directory.path().join("fixture.sqlite3-journal");
    fs::write(&journal, b"synthetic journal").unwrap();
    assert_eq!(preflight(&path)["issues"]["unsettled-database"], 1);
    fs::remove_file(&journal).unwrap();

    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE playlists;").unwrap();
    }
    assert_eq!(preflight(&path)["issues"]["invalid-structure"], 1);
}

#[test]
fn preflight_reads_a_closed_wal_database_without_creating_sidecars() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture.sqlite3");
    initialize_v2(&path);
    {
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "wal"
        );
        insert_v2_summary(&db, "web-local", "PLAYLIST-A", 0, "TITLE-A");
        assert_eq!(preflight(&path)["issues"]["unsettled-database"], 1);
    }
    assert!(!has_sqlite_sidecars(&path));
    let report = preflight(&path);
    assert_eq!(report["status"], "checked");
    assert_eq!(report["schemaVersion"], 3);
}
