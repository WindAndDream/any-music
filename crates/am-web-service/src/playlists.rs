use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::{
    error::ServiceError,
    identity::{Actor, Permission},
};

const APPLICATION_ID: i64 = 0x414d5750;
pub(crate) const PLAYLIST_DATABASE_VERSION: (i64, i64) = (APPLICATION_ID, 1);
const MAX_PLAYLISTS: i64 = 1000;
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) fn playlist_database_version(db: &Connection) -> rusqlite::Result<(i64, i64)> {
    Ok((
        db.pragma_query_value(None, "application_id", |row| row.get(0))?,
        db.pragma_query_value(None, "user_version", |row| row.get(0))?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlaylistInput {
    name: String,
    #[serde(default)]
    description: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Playlist {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    created_at_ms: i64,
}

pub struct PlaylistStore(Connection);

impl PlaylistStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match playlist_database_version(&tx)? {
            PLAYLIST_DATABASE_VERSION => {}
            (0, 0)
                if !tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
                    row.get(0)
                })? =>
            {
                tx.execute_batch(
                    "CREATE TABLE playlists (
                        sequence INTEGER PRIMARY KEY,
                        owner TEXT NOT NULL,
                        id TEXT NOT NULL UNIQUE,
                        name TEXT NOT NULL,
                        description TEXT,
                        created_at_ms INTEGER NOT NULL
                    ) STRICT;
                    CREATE INDEX playlists_owner ON playlists (owner, sequence);",
                )?;
                tx.pragma_update(None, "application_id", APPLICATION_ID)?;
                tx.pragma_update(None, "user_version", PLAYLIST_DATABASE_VERSION.1)?;
            }
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        tx.commit()?;
        Ok(Self(db))
    }

    pub(crate) fn list(&self, actor: &Actor) -> Result<Vec<Playlist>, ServiceError> {
        if !actor.allows(Permission::Read) {
            return Err(ServiceError::Forbidden);
        }
        self.read(&actor.local_user_id)
            .map_err(|_| ServiceError::ReadFailed)
    }

    fn read(&self, owner: &str) -> rusqlite::Result<Vec<Playlist>> {
        let mut query = self.0.prepare(
            "SELECT id, name, description, created_at_ms FROM playlists WHERE owner = ? ORDER BY sequence"
        )?;
        query
            .query_map([owner], |row| {
                Ok(Playlist {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at_ms: row.get(3)?,
                })
            })?
            .collect()
    }

    pub(crate) fn create(
        &mut self,
        actor: &Actor,
        input: PlaylistInput,
    ) -> Result<Playlist, ServiceError> {
        if !actor.allows(Permission::Create) {
            return Err(ServiceError::Forbidden);
        }
        let name = normalize_name(&input.name);
        if name.is_empty() {
            return Err(ServiceError::Invalid("歌单名称不能为空。"));
        }
        if name.encode_utf16().count() > 80 {
            return Err(ServiceError::Invalid("歌单名称不能超过 80 个字符。"));
        }
        let description: String = input.description.nfkc().collect();
        let description = description.trim_matches(js_whitespace);
        if description.encode_utf16().count() > 500 {
            return Err(ServiceError::Invalid("歌单简介不能超过 500 字。"));
        }
        let key = name.to_lowercase();
        let write_failed = |_| ServiceError::WriteFailed;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(write_failed)?;
        let owner = &actor.local_user_id;
        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE owner = ?",
                [owner],
                |row| row.get(0),
            )
            .map_err(write_failed)?;
        if count >= MAX_PLAYLISTS {
            return Err(ServiceError::Limit);
        }
        {
            let mut query = tx
                .prepare("SELECT name FROM playlists WHERE owner = ?")
                .map_err(write_failed)?;
            let names = query
                .query_map([owner], |row| row.get::<_, String>(0))
                .map_err(write_failed)?;
            for other in names {
                if normalize_name(&other.map_err(write_failed)?).to_lowercase() == key {
                    return Err(ServiceError::Invalid("已存在同名歌单，请换一个名称。"));
                }
            }
        }

        let created_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
            .ok_or(ServiceError::WriteFailed)?;
        let playlist = Playlist {
            id: format!("playlist:{}", Uuid::new_v4()),
            name,
            description: (!description.is_empty()).then(|| description.to_owned()),
            created_at_ms,
        };
        tx.execute("INSERT INTO playlists (owner, id, name, description, created_at_ms) VALUES (?, ?, ?, ?, ?)",
            params![owner, playlist.id, playlist.name, playlist.description, playlist.created_at_ms]).map_err(write_failed)?;
        tx.commit().map_err(write_failed)?;
        Ok(playlist)
    }
}

fn normalize_name(input: &str) -> String {
    let normalized: String = input.nfkc().collect();
    normalized
        .split(js_whitespace)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn js_whitespace(character: char) -> bool {
    character == '\u{feff}' || (character != '\u{85}' && character.is_whitespace())
}
