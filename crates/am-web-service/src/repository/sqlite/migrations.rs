use std::{
    collections::{BTreeMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};

use crate::domain::normalization::normalize_playlist_name_key;

pub(crate) const APPLICATION_ID: i64 = 0x414d5750;
pub(crate) const SCHEMA_VERSION_V1: i64 = 1;
pub(crate) const SCHEMA_VERSION_V2: i64 = 2;
pub(crate) const SCHEMA_VERSION_V3: i64 = 3;
pub(crate) const SCHEMA_VERSION_V4: i64 = 4;
pub(crate) const CURRENT_SCHEMA_VERSION: i64 = SCHEMA_VERSION_V4;
pub(crate) const DEFAULT_HISTORY_LIMIT: i64 = 500;

const V1_BASELINE_NAME: &str = "0001_v1_baseline";
const V1_BASELINE_SQL: &str = include_str!("sql/0001_v1_baseline.sql");
const V2_LIBRARY_NAME: &str = "0002_library_v2";
const V2_LIBRARY_SQL: &str = include_str!("sql/0002_library_v2.sql");
const V3_COVERS_NAME: &str = "0003_playlist_covers_v3";
const V3_COVERS_SQL: &str = include_str!("sql/0003_playlist_covers_v3.sql");
const V4_ACCOUNTS_NAME: &str = "0004_source_accounts_v4";
const V4_ACCOUNTS_SQL: &str = include_str!("sql/0004_source_accounts_v4.sql");

pub(crate) const V1_PLAYLISTS_COLUMNS: &str = "sequence:INTEGER:0:1|owner:TEXT:1:0|id:TEXT:1:0|name:TEXT:1:0|description:TEXT:0:0|created_at_ms:INTEGER:1:0";
pub(crate) const V2_PLAYLISTS_COLUMNS: &str = "owner_id:TEXT:1:1|id:TEXT:1:2|sort_order:INTEGER:1:0|name:TEXT:1:0|name_normalized:TEXT:1:0|description:TEXT:0:0|cover_ref:TEXT:0:0|revision:INTEGER:1:0|created_at_ms:INTEGER:1:0|updated_at_ms:INTEGER:1:0";
pub(crate) const V3_COVERS_COLUMNS: &str = "owner_id:TEXT:1:1|cover_id:TEXT:1:2|mime_type:TEXT:1:0|size_bytes:INTEGER:1:0|sha256:TEXT:1:0|data:BLOB:1:0|created_at_ms:INTEGER:1:0";
pub(crate) const V4_ACCOUNT_TABLES: &[&str] = &["source_accounts", "source_account_credentials"];
pub(crate) const V2_REQUIRED_TABLES: &[&str] = &[
    "schema_migrations",
    "users",
    "user_identity_bindings",
    "tracks",
    "playlists",
    "playlist_tracks",
    "custom_tracks",
    "playback_history",
    "user_kv_namespaces",
];

pub(crate) fn database_version(db: &Connection) -> rusqlite::Result<(i64, i64)> {
    Ok((
        db.pragma_query_value(None, "application_id", |row| row.get(0))?,
        db.pragma_query_value(None, "user_version", |row| row.get(0))?,
    ))
}

pub(crate) fn sql_checksum(sql: &str) -> String {
    let digest = Sha256::digest(sql.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub(crate) fn v1_checksum() -> String {
    sql_checksum(V1_BASELINE_SQL)
}

pub(crate) fn v2_checksum() -> String {
    sql_checksum(V2_LIBRARY_SQL)
}

pub(crate) fn v3_checksum() -> String {
    sql_checksum(V3_COVERS_SQL)
}

pub(crate) fn v4_checksum() -> String {
    sql_checksum(V4_ACCOUNTS_SQL)
}

pub(crate) fn has_valid_v1_playlists_table(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_list
         WHERE schema = 'main' AND name = 'playlists' AND type = 'table' AND strict = 1 AND ncol = 6)
         AND (SELECT group_concat(name || ':' || type || ':' || \"notnull\" || ':' || pk, '|')
              FROM (SELECT * FROM pragma_table_info('playlists') ORDER BY cid)) = ?1",
        [V1_PLAYLISTS_COLUMNS],
        |row| row.get::<_, Option<bool>>(0),
    )
    .map(|value| value.unwrap_or(false))
}

pub(crate) fn has_valid_v2_schema(db: &Connection) -> rusqlite::Result<bool> {
    if !has_valid_v2_tables(db)? {
        return Ok(false);
    }
    verify_recorded_migrations(db, SCHEMA_VERSION_V2)
}

pub(crate) fn has_valid_v3_schema(db: &Connection) -> rusqlite::Result<bool> {
    if !has_valid_v3_tables(db)? {
        return Ok(false);
    }
    verify_recorded_migrations(db, SCHEMA_VERSION_V3)
}

pub(crate) fn has_valid_v4_schema(db: &Connection) -> rusqlite::Result<bool> {
    if !has_valid_v3_tables(db)? {
        return Ok(false);
    }
    for table in V4_ACCOUNT_TABLES {
        let exists: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_list
             WHERE schema = 'main' AND name = ?1 AND type = 'table' AND strict = 1)",
            [table],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(false);
        }
    }
    let fk_violations: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_foreign_key_check)",
        [],
        |row| row.get(0),
    )?;
    if fk_violations {
        return Ok(false);
    }
    verify_recorded_migrations(db, SCHEMA_VERSION_V4)
}

fn has_valid_v3_tables(db: &Connection) -> rusqlite::Result<bool> {
    if !has_valid_v2_tables(db)? {
        return Ok(false);
    }
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_list
         WHERE schema = 'main' AND name = 'playlist_covers' AND type = 'table' AND strict = 1 AND ncol = 7)
         AND (SELECT group_concat(name || ':' || type || ':' || \"notnull\" || ':' || pk, '|')
              FROM (SELECT * FROM pragma_table_info('playlist_covers') ORDER BY cid)) = ?1",
        [V3_COVERS_COLUMNS],
        |row| row.get::<_, Option<bool>>(0),
    )
    .map(|value| value.unwrap_or(false))
}

fn has_valid_v2_tables(db: &Connection) -> rusqlite::Result<bool> {
    for table in V2_REQUIRED_TABLES {
        let exists: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_list
             WHERE schema = 'main' AND name = ?1 AND type = 'table' AND strict = 1)",
            [table],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(false);
        }
    }
    let playlists_ok = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_list
             WHERE schema = 'main' AND name = 'playlists' AND type = 'table' AND strict = 1 AND ncol = 10)
             AND (SELECT group_concat(name || ':' || type || ':' || \"notnull\" || ':' || pk, '|')
                  FROM (SELECT * FROM pragma_table_info('playlists') ORDER BY cid)) = ?1",
            [V2_PLAYLISTS_COLUMNS],
            |row| row.get::<_, Option<bool>>(0),
        )?
        .unwrap_or(false);
    if !playlists_ok {
        return Ok(false);
    }
    let fk_violations: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_foreign_key_check)",
        [],
        |row| row.get(0),
    )?;
    Ok(!fk_violations)
}

fn verify_recorded_migrations(db: &Connection, target_version: i64) -> rusqlite::Result<bool> {
    let mut stmt =
        db.prepare("SELECT version, name, checksum FROM main.schema_migrations ORDER BY version")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut expected = vec![
        (
            SCHEMA_VERSION_V1,
            V1_BASELINE_NAME.to_owned(),
            v1_checksum(),
        ),
        (SCHEMA_VERSION_V2, V2_LIBRARY_NAME.to_owned(), v2_checksum()),
    ];
    if target_version >= SCHEMA_VERSION_V3 {
        expected.push((SCHEMA_VERSION_V3, V3_COVERS_NAME.to_owned(), v3_checksum()));
    }
    if target_version >= SCHEMA_VERSION_V4 {
        expected.push((
            SCHEMA_VERSION_V4,
            V4_ACCOUNTS_NAME.to_owned(),
            v4_checksum(),
        ));
    }
    Ok(rows == expected)
}

pub(crate) fn run_migrations(db: &mut Connection) -> rusqlite::Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match database_version(&tx)? {
        (APPLICATION_ID, SCHEMA_VERSION_V4) => {
            if !has_valid_v4_schema(&tx)? {
                return Err(rusqlite::Error::InvalidQuery);
            }
        }
        (APPLICATION_ID, SCHEMA_VERSION_V3) => {
            if !has_valid_v3_schema(&tx)? {
                return Err(rusqlite::Error::InvalidQuery);
            }
            migrate_v3_to_v4(&tx)?;
        }
        (APPLICATION_ID, SCHEMA_VERSION_V2) => {
            if !has_valid_v2_schema(&tx)? {
                return Err(rusqlite::Error::InvalidQuery);
            }
            migrate_v2_to_v3(&tx)?;
            migrate_v3_to_v4(&tx)?;
        }
        (APPLICATION_ID, SCHEMA_VERSION_V1) => {
            migrate_v1_to_v2(&tx)?;
            migrate_v2_to_v3(&tx)?;
            migrate_v3_to_v4(&tx)?;
        }
        (0, 0) if is_empty_database(&tx)? => {
            bootstrap_v4(&tx)?;
        }
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    tx.commit()
}

fn is_empty_database(tx: &Transaction<'_>) -> rusqlite::Result<bool> {
    let has_objects: bool =
        tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
            row.get(0)
        })?;
    Ok(!has_objects)
}

fn bootstrap_v4(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let now_ms = current_time_ms()?;
    tx.execute_batch(V2_LIBRARY_SQL)?;
    tx.execute_batch(V3_COVERS_SQL)?;
    tx.execute_batch(V4_ACCOUNTS_SQL)?;
    record_migration(
        tx,
        SCHEMA_VERSION_V1,
        V1_BASELINE_NAME,
        &v1_checksum(),
        now_ms,
    )?;
    record_migration(
        tx,
        SCHEMA_VERSION_V2,
        V2_LIBRARY_NAME,
        &v2_checksum(),
        now_ms,
    )?;
    record_migration(
        tx,
        SCHEMA_VERSION_V3,
        V3_COVERS_NAME,
        &v3_checksum(),
        now_ms,
    )?;
    record_migration(
        tx,
        SCHEMA_VERSION_V4,
        V4_ACCOUNTS_NAME,
        &v4_checksum(),
        now_ms,
    )?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION_V4)?;
    Ok(())
}

fn migrate_v2_to_v3(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let now_ms = current_time_ms()?;
    tx.execute_batch(V3_COVERS_SQL)?;
    record_migration(
        tx,
        SCHEMA_VERSION_V3,
        V3_COVERS_NAME,
        &v3_checksum(),
        now_ms,
    )?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION_V3)?;
    if !has_valid_v3_schema(tx)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

fn migrate_v3_to_v4(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let now_ms = current_time_ms()?;
    tx.execute_batch(V4_ACCOUNTS_SQL)?;
    record_migration(
        tx,
        SCHEMA_VERSION_V4,
        V4_ACCOUNTS_NAME,
        &v4_checksum(),
        now_ms,
    )?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION_V4)?;
    if !has_valid_v4_schema(tx)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

struct LegacyPlaylistRow {
    owner: String,
    id: String,
    name: String,
    name_normalized: String,
    description: Option<String>,
    created_at_ms: i64,
}

fn migrate_v1_to_v2(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    if !has_valid_v1_playlists_table(tx)? {
        return Err(rusqlite::Error::InvalidQuery);
    }

    let legacy_rows = read_and_validate_v1_rows(tx)?;
    let now_ms = current_time_ms()?;

    tx.execute_batch(
        "DROP INDEX IF EXISTS playlists_owner;
         ALTER TABLE playlists RENAME TO playlists_v1_legacy;",
    )?;
    tx.execute_batch(V2_LIBRARY_SQL)?;

    // Seed users deterministically from distinct legacy playlist owners.
    let mut owner_bounds: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for row in &legacy_rows {
        owner_bounds
            .entry(row.owner.clone())
            .and_modify(|(min_ts, max_ts)| {
                *min_ts = (*min_ts).min(row.created_at_ms);
                *max_ts = (*max_ts).max(row.created_at_ms);
            })
            .or_insert((row.created_at_ms, row.created_at_ms));
    }
    {
        let mut insert_user = tx.prepare(
            "INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
             VALUES (?1, '', 1, ?2, ?3, ?4)",
        )?;
        for (owner_id, (created_at_ms, updated_at_ms)) in owner_bounds {
            insert_user.execute(params![
                owner_id,
                DEFAULT_HISTORY_LIMIT,
                created_at_ms,
                updated_at_ms
            ])?;
        }
    }

    // Copy playlists preserving per-owner sequence order and original display names.
    {
        let mut per_owner_order: BTreeMap<String, i64> = BTreeMap::new();
        let mut insert_playlist = tx.prepare(
            "INSERT INTO playlists (
                owner_id, id, sort_order, name, name_normalized,
                description, cover_ref, revision, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 1, ?7, ?7)",
        )?;
        for row in legacy_rows {
            let next_order = per_owner_order.entry(row.owner.clone()).or_insert(0);
            let sort_order = *next_order;
            *next_order += 1;
            insert_playlist.execute(params![
                row.owner,
                row.id,
                sort_order,
                row.name,
                row.name_normalized,
                row.description,
                row.created_at_ms
            ])?;
        }
    }

    tx.execute_batch("DROP TABLE playlists_v1_legacy;")?;
    record_migration(
        tx,
        SCHEMA_VERSION_V1,
        V1_BASELINE_NAME,
        &v1_checksum(),
        now_ms,
    )?;
    record_migration(
        tx,
        SCHEMA_VERSION_V2,
        V2_LIBRARY_NAME,
        &v2_checksum(),
        now_ms,
    )?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION_V2)?;

    if !has_valid_v2_schema(tx)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

fn read_and_validate_v1_rows(tx: &Transaction<'_>) -> rusqlite::Result<Vec<LegacyPlaylistRow>> {
    let mut stmt = tx.prepare(
        "SELECT owner, id, name, description, created_at_ms FROM playlists ORDER BY sequence ASC",
    )?;
    let raw_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut seen_ids: HashSet<(String, String)> = HashSet::with_capacity(raw_rows.len());
    let mut seen_names: HashSet<(String, String)> = HashSet::with_capacity(raw_rows.len());
    let mut validated = Vec::with_capacity(raw_rows.len());

    for (owner, id, name, description, created_at_ms) in raw_rows {
        if owner.trim().is_empty()
            || id.trim().is_empty()
            || name.trim().is_empty()
            || created_at_ms < 0
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let name_normalized = normalize_playlist_name_key(&name);
        if name_normalized.is_empty() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        if !seen_ids.insert((owner.clone(), id.clone()))
            || !seen_names.insert((owner.clone(), name_normalized.clone()))
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        validated.push(LegacyPlaylistRow {
            owner,
            id,
            name,
            name_normalized,
            description,
            created_at_ms,
        });
    }
    Ok(validated)
}

fn record_migration(
    tx: &Transaction<'_>,
    version: i64,
    name: &str,
    checksum: &str,
    applied_at_ms: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO schema_migrations (version, name, checksum, applied_at_ms)
         VALUES (?1, ?2, ?3, ?4)",
        params![version, name, checksum, applied_at_ms],
    )?;
    Ok(())
}

pub(crate) fn current_time_ms() -> rusqlite::Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .ok_or(rusqlite::Error::InvalidQuery)
}
