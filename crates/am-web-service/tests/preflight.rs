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

fn initialize(path: &Path) {
    drop(PlaylistStore::open(path).unwrap());
}

fn insert_summary(db: &Connection, owner: &str, id: &str) {
    db.execute(
        "INSERT INTO playlists (owner, id, name, description, created_at_ms)
             VALUES (?1, ?2, 'TITLE-A', 'DESCRIPTION-A', 123)",
        params![owner, id],
    )
    .unwrap();
}

fn add_summary(path: &Path, owner: &str, id: &str) {
    insert_summary(&Connection::open(path).unwrap(), owner, id);
}

#[test]
fn preflight_neither_creates_missing_files_nor_changes_empty_or_owned_data() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture #1.sqlite3");
    let absent = preflight(&path);
    assert_eq!(absent["source"], "sqlite-playlists");
    assert_eq!(absent["status"], "absent");

    initialize(&path);
    let empty = preflight(&path);
    assert_eq!(empty["status"], "empty");
    assert_eq!(empty["counts"]["playlists"], 0);

    add_summary(&path, "web-local", "PLAYLIST-A");
    let checked = preflight(&path);
    assert_eq!(checked["status"], "checked");
    assert_eq!(
        checked["counts"],
        json!({ "playlists": 1, "installationOwned": 1, "unassigned": 0, "otherOwner": 0 })
    );
}

#[test]
fn preflight_distinguishes_missing_assignment_from_conflicting_owners() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture.sqlite3");
    initialize(&path);
    add_summary(&path, " \t", "PLAYLIST-A");

    let report = preflight(&path);
    assert_eq!(report["status"], "needs-confirmation");
    assert_eq!(report["issues"]["owner-unassigned"], 1);

    add_summary(&path, "web-local", "PLAYLIST-B");
    add_summary(&path, "OWNER-B", "PLAYLIST-C");
    let report = preflight(&path);
    assert_eq!(report["status"], "blocked");
    assert_eq!(report["issues"]["owner-conflict"], 1);
    assert_eq!(
        report["counts"],
        json!({ "playlists": 3, "installationOwned": 1, "unassigned": 1, "otherOwner": 1 })
    );
}

#[test]
fn preflight_blocks_corrupt_structures_unknown_versions_and_journal_sidecars() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture.sqlite3");
    fs::write(&path, b"not a SQLite database").unwrap();
    assert_eq!(preflight(&path)["issues"]["invalid-structure"], 1);
    fs::remove_file(&path).unwrap();

    initialize(&path);
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", 2).unwrap();
    assert_eq!(preflight(&path)["issues"]["unsupported-schema"], 1);
    db.pragma_update(None, "user_version", 1).unwrap();

    let journal = directory.path().join("fixture.sqlite3-journal");
    fs::write(&journal, b"synthetic journal").unwrap();
    assert_eq!(preflight(&path)["issues"]["unsettled-database"], 1);
    fs::remove_file(&journal).unwrap();

    db.execute_batch("DROP TABLE playlists;").unwrap();
    assert_eq!(preflight(&path)["issues"]["invalid-structure"], 1);
}

#[test]
fn preflight_reads_a_closed_wal_database_without_creating_sidecars() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("fixture.sqlite3");
    initialize(&path);
    {
        let db = Connection::open(&path).unwrap();
        assert_eq!(
            db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0))
                .unwrap(),
            "wal"
        );
        insert_summary(&db, "web-local", "PLAYLIST-A");
        assert_eq!(preflight(&path)["issues"]["unsettled-database"], 1);
    }
    assert_eq!(snapshot(directory.path()).len(), 1);
    assert_eq!(preflight(&path)["status"], "checked");
}
