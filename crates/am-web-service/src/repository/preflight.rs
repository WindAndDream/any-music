use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::ErrorKind,
    path::Path,
};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use url::Url;

use crate::{
    auth::Actor,
    repository::sqlite::migrations::{
        APPLICATION_ID, SCHEMA_VERSION_V1, SCHEMA_VERSION_V2, SCHEMA_VERSION_V3, SCHEMA_VERSION_V4,
        database_version, has_valid_v1_playlists_table, has_valid_v2_schema, has_valid_v3_schema,
        has_valid_v4_schema,
    },
};

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaylistCounts {
    playlists: usize,
    installation_owned: usize,
    unassigned: usize,
    other_owner: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylistPreflight {
    source: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    schema_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts: Option<PlaylistCounts>,
    issues: BTreeMap<&'static str, usize>,
}

pub fn inspect_local_playlists(path: &Path) -> LocalPlaylistPreflight {
    let (status, schema_version, counts, issues) = match inspect(path) {
        Ok(None) => ("absent", None, None, BTreeMap::new()),
        Err(code) => ("blocked", None, None, BTreeMap::from([(code, 1)])),
        Ok(Some((version, counts, invalid_rows))) => {
            let status = if invalid_rows > 0 || counts.other_owner > 0 {
                "blocked"
            } else if counts.unassigned > 0 {
                "needs-confirmation"
            } else if counts.playlists == 0 {
                "empty"
            } else {
                "checked"
            };
            let issues = BTreeMap::from([
                ("invalid-records", invalid_rows),
                ("owner-conflict", counts.other_owner),
                ("owner-unassigned", counts.unassigned),
            ]);
            (status, Some(version), Some(counts), issues)
        }
    };
    LocalPlaylistPreflight {
        source: "sqlite-playlists",
        status,
        schema_version,
        counts,
        issues,
    }
}

fn inspect(path: &Path) -> Result<Option<(i64, PlaylistCounts, usize)>, &'static str> {
    let unreadable = |_| "storage-unreadable";
    let path = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(unreadable(error)),
    };
    if !fs::metadata(&path).map_err(unreadable)?.is_file() {
        return Err("storage-unreadable");
    }
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        if Path::new(&sidecar).try_exists().map_err(unreadable)? {
            return Err("unsettled-database");
        }
    }
    // The caller stops the writer first. Immutable mode avoids sidecar writes even in WAL mode.
    let mut uri = Url::from_file_path(path).map_err(|()| "storage-unreadable")?;
    uri.query_pairs_mut().append_pair("immutable", "1");
    let db = Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|_| "storage-unreadable")?;
    let (app_id, user_version) = database_version(&db).map_err(|_| "invalid-structure")?;
    if app_id != APPLICATION_ID
        || (user_version != SCHEMA_VERSION_V1
            && user_version != SCHEMA_VERSION_V2
            && user_version != SCHEMA_VERSION_V3
            && user_version != SCHEMA_VERSION_V4)
    {
        return Err("unsupported-schema");
    }
    let integrity: String = db
        .query_row("PRAGMA main.integrity_check(1)", [], |row| row.get(0))
        .map_err(|_| "invalid-structure")?;
    if integrity != "ok" {
        return Err("invalid-structure");
    }

    let valid_schema = match user_version {
        SCHEMA_VERSION_V1 => has_valid_v1_playlists_table(&db).map_err(|_| "invalid-structure")?,
        SCHEMA_VERSION_V2 => has_valid_v2_schema(&db).map_err(|_| "invalid-structure")?,
        SCHEMA_VERSION_V3 => has_valid_v3_schema(&db).map_err(|_| "invalid-structure")?,
        SCHEMA_VERSION_V4 => has_valid_v4_schema(&db).map_err(|_| "invalid-structure")?,
        _ => false,
    };
    if !valid_schema {
        return Err("invalid-structure");
    }

    let installation = Actor::local_installation();
    let (counts, invalid_rows) = scan_playlists(&db, user_version, &installation.local_user_id)
        .map_err(|_| "invalid-structure")?;
    Ok(Some((user_version, counts, invalid_rows)))
}

fn scan_playlists(
    db: &Connection,
    schema_version: i64,
    expected_owner: &str,
) -> rusqlite::Result<(PlaylistCounts, usize)> {
    let query = match schema_version {
        SCHEMA_VERSION_V1 => "SELECT owner, id, name, created_at_ms FROM main.playlists",
        SCHEMA_VERSION_V2 | SCHEMA_VERSION_V3 | SCHEMA_VERSION_V4 => {
            "SELECT owner_id, id, name, created_at_ms FROM main.playlists"
        }
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let mut counts = PlaylistCounts::default();
    let mut invalid_rows = 0;
    let mut stmt = db.prepare(query)?;
    let mut rows = stmt.query([])?;
    let mut ids = HashSet::new();
    while let Some(row) = rows.next()? {
        counts.playlists += 1;
        let owner = row.get_ref(0)?.as_str()?.to_owned();
        match owner.as_str() {
            value if value == expected_owner => counts.installation_owned += 1,
            value if value.trim().is_empty() => counts.unassigned += 1,
            _ => counts.other_owner += 1,
        }
        let id: String = row.get(1)?;
        let unique_key = match schema_version {
            SCHEMA_VERSION_V1 => (String::new(), id.clone()),
            _ => (owner, id.clone()),
        };
        if id.trim().is_empty()
            || row.get_ref(2)?.as_str()?.trim().is_empty()
            || row.get::<_, i64>(3)? < 0
            || !ids.insert(unique_key)
        {
            invalid_rows += 1;
        }
    }
    Ok((counts, invalid_rows))
}
