use rusqlite::{OptionalExtension, TransactionBehavior, ffi, params};
use uuid::Uuid;

use crate::{
    domain::playlist::{PlaylistSummary, ValidatedNewPlaylist},
    repository::{
        PlaylistRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::{DEFAULT_HISTORY_LIMIT, current_time_ms},
        },
    },
};

impl PlaylistRepository for SqliteStore {
    async fn list_playlists(&self, owner_id: String) -> Result<Vec<PlaylistSummary>, RepoError> {
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, description, created_at_ms
                     FROM playlists
                     WHERE owner_id = ?1
                     ORDER BY sort_order ASC, created_at_ms ASC, id ASC",
                )
                .map_err(|_| RepoError::ReadFailed)?;
            let rows = stmt
                .query_map([&owner_id], |row| {
                    Ok(PlaylistSummary {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        description: row.get(2)?,
                        created_at_ms: row.get(3)?,
                    })
                })
                .map_err(|_| RepoError::ReadFailed)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| RepoError::ReadFailed)
        })
        .await
    }

    async fn create_playlist(
        &self,
        owner_id: String,
        new_playlist: ValidatedNewPlaylist,
        max_playlists: i64,
    ) -> Result<PlaylistSummary, RepoError> {
        self.write(move |conn| {
            let created_at_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            tx.execute(
                "INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
                 VALUES (?1, '', 1, ?2, ?3, ?3)
                 ON CONFLICT (id) DO NOTHING",
                params![&owner_id, DEFAULT_HISTORY_LIMIT, created_at_ms],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            let deleted_at_ms: Option<i64> = tx
                .query_row(
                    "SELECT deleted_at_ms FROM users WHERE id = ?1",
                    [&owner_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?
                .flatten();
            if deleted_at_ms.is_some() {
                return Err(RepoError::UserRetired);
            }

            let count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM playlists WHERE owner_id = ?1",
                    [&owner_id],
                    |row| row.get(0),
                )
                .map_err(|_| RepoError::WriteFailed)?;
            if count >= max_playlists {
                return Err(RepoError::PlaylistLimitExceeded);
            }

            let sort_order: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM playlists WHERE owner_id = ?1",
                    [&owner_id],
                    |row| row.get(0),
                )
                .map_err(|_| RepoError::WriteFailed)?;

            let playlist = PlaylistSummary {
                id: format!("playlist:{}", Uuid::new_v4()),
                name: new_playlist.name,
                description: new_playlist.description,
                created_at_ms,
            };

            let inserted = tx.execute(
                "INSERT INTO playlists (
                    owner_id, id, sort_order, name, name_normalized,
                    description, cover_ref, revision, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 1, ?7, ?7)",
                params![
                    &owner_id,
                    &playlist.id,
                    sort_order,
                    &playlist.name,
                    &new_playlist.name_normalized,
                    &playlist.description,
                    playlist.created_at_ms,
                ],
            );
            if let Err(error) = inserted {
                return Err(map_insert_error(error));
            }

            tx.execute(
                "UPDATE users SET library_revision = library_revision + 1, updated_at_ms = ?2 WHERE id = ?1",
                params![&owner_id, created_at_ms],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(playlist)
        })
        .await
    }
}

fn map_insert_error(error: rusqlite::Error) -> RepoError {
    match error {
        rusqlite::Error::SqliteFailure(sqlite_err, _)
            if sqlite_err.extended_code == ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            RepoError::DuplicatePlaylistName
        }
        _ => RepoError::WriteFailed,
    }
}
