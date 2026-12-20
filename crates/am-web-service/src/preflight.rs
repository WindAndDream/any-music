use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use url::Url;

use crate::{
    identity::Actor,
    playlists::{PLAYLIST_DATABASE_VERSION, playlist_database_version},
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
pub struct LocalPlaylistPreflight {
    source: &'static str,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    counts: Option<PlaylistCounts>,
    issues: BTreeMap<&'static str, usize>,
}

pub fn inspect_local_playlists(path: &Path) -> LocalPlaylistPreflight {
    let (status, counts, issues) = match inspect(path) {
        Ok(None) => ("absent", None, BTreeMap::new()),
        Err(code) => ("blocked", None, BTreeMap::from([(code, 1)])),
        Ok(Some((counts, invalid_rows))) => {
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
            (status, Some(counts), issues)
        }
    };
    LocalPlaylistPreflight {
        source: "sqlite-playlists",
        status,
        counts,
        issues,
    }
}

fn inspect(path: &Path) -> Result<Option<(PlaylistCounts, usize)>, &'static str> {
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
    if playlist_database_version(&db).map_err(|_| "invalid-structure")? != PLAYLIST_DATABASE_VERSION
    {
        return Err("unsupported-schema");
    }
    let integrity: String = db
        .query_row("PRAGMA main.integrity_check(1)", [], |row| row.get(0))
        .map_err(|_| "invalid-structure")?;
    if integrity != "ok" {
        return Err("invalid-structure");
    }
    let valid_schema: bool = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_list
             WHERE schema = 'main' AND name = 'playlists' AND type = 'table' AND strict = 1 AND ncol = 6)
             AND (SELECT group_concat(name || ':' || type || ':' || \"notnull\" || ':' || pk, '|')
                  FROM (SELECT * FROM pragma_table_info('playlists') ORDER BY cid))
                = 'sequence:INTEGER:0:1|owner:TEXT:1:0|id:TEXT:1:0|name:TEXT:1:0|description:TEXT:0:0|created_at_ms:INTEGER:1:0'",
            [],
            |row| row.get::<_, Option<bool>>(0),
        )
        .map_err(|_| "invalid-structure")?
        .unwrap_or(false);
    if !valid_schema {
        return Err("invalid-structure");
    }

    let installation = Actor::local_installation();
    let (counts, invalid_rows) =
        scan_playlists(&db, &installation.local_user_id).map_err(|_| "invalid-structure")?;
    Ok(Some((counts, invalid_rows)))
}

fn scan_playlists(
    db: &Connection,
    expected_owner: &str,
) -> rusqlite::Result<(PlaylistCounts, usize)> {
    let mut counts = PlaylistCounts::default();
    let mut invalid_rows = 0;
    let mut stmt = db.prepare("SELECT owner, id, name, created_at_ms FROM main.playlists")?;
    let mut rows = stmt.query([])?;
    let mut ids = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        counts.playlists += 1;
        match row.get_ref(0)?.as_str()? {
            owner if owner == expected_owner => counts.installation_owned += 1,
            owner if owner.trim().is_empty() => counts.unassigned += 1,
            _ => counts.other_owner += 1,
        }
        let id: String = row.get(1)?;
        if id.trim().is_empty()
            || row.get_ref(2)?.as_str()?.trim().is_empty()
            || row.get::<_, i64>(3)? < 0
            || !ids.insert(id)
        {
            invalid_rows += 1;
        }
    }
    Ok((counts, invalid_rows))
}
