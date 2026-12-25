use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, ffi, params};
use uuid::Uuid;

use crate::{
    domain::playlist::{
        PlaylistDetail, PlaylistSummary, ValidatedNewPlaylist, ValidatedPlaylistOrder,
        ValidatedPlaylistPatch, ValidatedPlaylistTracks,
    },
    repository::{
        PlaylistRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::current_time_ms,
            user_repo::{bump_library_revision, ensure_active_user, read_active_user},
        },
    },
};

impl PlaylistRepository for SqliteStore {
    async fn list_playlists(&self, owner_id: String) -> Result<Vec<PlaylistSummary>, RepoError> {
        self.read(move |conn| {
            read_active_user(conn, &owner_id)?;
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

    async fn get_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
    ) -> Result<PlaylistDetail, RepoError> {
        self.read(move |conn| {
            read_active_user(conn, &owner_id)?;
            load_playlist_detail(conn, &owner_id, &playlist_id, RepoError::ReadFailed)?
                .ok_or(RepoError::NotFound)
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

            ensure_active_user(&tx, &owner_id, created_at_ms)?;

            let count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM playlists WHERE owner_id = ?1",
                    [&owner_id],
                    |row| row.get(0),
                )
                .map_err(|_| RepoError::WriteFailed)?;
            if count >= max_playlists {
                return Err(RepoError::LimitExceeded);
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
                return Err(map_playlist_write_error(error));
            }

            bump_library_revision(&tx, &owner_id, created_at_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(playlist)
        })
        .await
    }

    async fn update_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
        patch: ValidatedPlaylistPatch,
    ) -> Result<(PlaylistDetail, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing = tx
                .query_row(
                    "SELECT name, name_normalized, description, cover_ref, revision, created_at_ms
                     FROM playlists
                     WHERE owner_id = ?1 AND id = ?2",
                    params![&owner_id, &playlist_id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, Option<String>>(2)?,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, i64>(4)?,
                            row.get::<_, i64>(5)?,
                        ))
                    },
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?
                .ok_or(RepoError::NotFound)?;

            let (cur_name, cur_name_norm, cur_desc, cur_cover, cur_rev, created_at_ms) = existing;
            if let Some(expected) = patch.expected_revision
                && expected != cur_rev
            {
                return Err(RepoError::RevisionConflict);
            }

            let (next_name, next_name_norm) = patch.name.unwrap_or((cur_name, cur_name_norm));
            let next_desc = patch.description.unwrap_or(cur_desc);
            let next_cover = patch.cover_id.unwrap_or(cur_cover);
            let next_rev = cur_rev + 1;

            let updated = tx.execute(
                "UPDATE playlists
                 SET name = ?3, name_normalized = ?4, description = ?5,
                     cover_ref = ?6, revision = ?7, updated_at_ms = ?8
                 WHERE owner_id = ?1 AND id = ?2",
                params![
                    &owner_id,
                    &playlist_id,
                    &next_name,
                    &next_name_norm,
                    &next_desc,
                    &next_cover,
                    next_rev,
                    now_ms,
                ],
            );
            if let Err(error) = updated {
                return Err(map_playlist_write_error(error));
            }

            let track_ids =
                load_playlist_track_ids(&tx, &owner_id, &playlist_id, RepoError::WriteFailed)?;
            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;

            Ok((
                PlaylistDetail {
                    id: playlist_id,
                    name: next_name,
                    description: next_desc,
                    cover_id: next_cover,
                    track_ids,
                    revision: next_rev,
                    created_at_ms,
                    updated_at_ms: now_ms,
                },
                library_revision,
            ))
        })
        .await
    }

    async fn delete_playlist(
        &self,
        owner_id: String,
        playlist_id: String,
        expected_revision: Option<i64>,
    ) -> Result<i64, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let current_rev: i64 = tx
                .query_row(
                    "SELECT revision FROM playlists WHERE owner_id = ?1 AND id = ?2",
                    params![&owner_id, &playlist_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?
                .ok_or(RepoError::NotFound)?;

            if let Some(expected) = expected_revision
                && expected != current_rev
            {
                return Err(RepoError::RevisionConflict);
            }

            tx.execute(
                "DELETE FROM playlists WHERE owner_id = ?1 AND id = ?2",
                params![&owner_id, &playlist_id],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(library_revision)
        })
        .await
    }

    async fn reorder_playlists(
        &self,
        owner_id: String,
        order: ValidatedPlaylistOrder,
    ) -> Result<(Vec<String>, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            let user = ensure_active_user(&tx, &owner_id, now_ms)?;
            if let Some(expected) = order.expected_library_revision
                && expected != user.library_revision
            {
                return Err(RepoError::RevisionConflict);
            }

            let existing_ids: Vec<String> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT id FROM playlists
                         WHERE owner_id = ?1
                         ORDER BY sort_order ASC, created_at_ms ASC, id ASC",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map([&owner_id], |row| row.get(0))
                    .map_err(|_| RepoError::WriteFailed)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(|_| RepoError::WriteFailed)?
            };

            let owned_set: HashSet<&str> = existing_ids.iter().map(String::as_str).collect();
            for requested in &order.playlist_ids {
                if !owned_set.contains(requested.as_str()) {
                    return Err(RepoError::NotFound);
                }
            }

            let requested_set: HashSet<String> = order.playlist_ids.iter().cloned().collect();
            let mut final_order = order.playlist_ids;
            for id in existing_ids {
                if !requested_set.contains(&id) {
                    final_order.push(id);
                }
            }

            {
                let mut update_stmt = tx
                    .prepare("UPDATE playlists SET sort_order = ?3 WHERE owner_id = ?1 AND id = ?2")
                    .map_err(|_| RepoError::WriteFailed)?;
                for (index, id) in final_order.iter().enumerate() {
                    update_stmt
                        .execute(params![&owner_id, id, index as i64])
                        .map_err(|_| RepoError::WriteFailed)?;
                }
            }

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok((final_order, library_revision))
        })
        .await
    }

    async fn replace_playlist_tracks(
        &self,
        owner_id: String,
        playlist_id: String,
        update: ValidatedPlaylistTracks,
    ) -> Result<(PlaylistDetail, i64), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing = tx
                .query_row(
                    "SELECT name, description, cover_ref, revision, created_at_ms
                     FROM playlists
                     WHERE owner_id = ?1 AND id = ?2",
                    params![&owner_id, &playlist_id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, Option<String>>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, i64>(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?
                .ok_or(RepoError::NotFound)?;

            let (name, description, cover_id, cur_rev, created_at_ms) = existing;
            if let Some(expected) = update.expected_revision
                && expected != cur_rev
            {
                return Err(RepoError::RevisionConflict);
            }

            // Verify every referenced track exists under this owner before mutating memberships.
            {
                let mut check_stmt = tx
                    .prepare(
                        "SELECT 1 FROM tracks WHERE owner_id = ?1 AND track_id = ?2",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                for track_id in &update.track_ids {
                    let exists: Option<i64> = check_stmt
                        .query_row(params![&owner_id, track_id], |row| row.get(0))
                        .optional()
                        .map_err(|_| RepoError::WriteFailed)?;
                    if exists.is_none() {
                        return Err(RepoError::MissingTrackReference);
                    }
                }
            }

            let existing_added: HashMap<String, i64> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT track_id, added_at_ms
                         FROM playlist_tracks
                         WHERE owner_id = ?1 AND playlist_id = ?2",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map(params![&owner_id, &playlist_id], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                    })
                    .map_err(|_| RepoError::WriteFailed)?;
                rows.collect::<rusqlite::Result<HashMap<_, _>>>()
                    .map_err(|_| RepoError::WriteFailed)?
            };

            tx.execute(
                "DELETE FROM playlist_tracks WHERE owner_id = ?1 AND playlist_id = ?2",
                params![&owner_id, &playlist_id],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            {
                let mut insert_stmt = tx
                    .prepare(
                        "INSERT INTO playlist_tracks (owner_id, playlist_id, track_id, position, added_at_ms)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                for (position, track_id) in update.track_ids.iter().enumerate() {
                    let added_at_ms = existing_added.get(track_id).copied().unwrap_or(now_ms);
                    insert_stmt
                        .execute(params![
                            &owner_id,
                            &playlist_id,
                            track_id,
                            position as i64,
                            added_at_ms,
                        ])
                        .map_err(map_playlist_track_error)?;
                }
            }

            let next_rev = cur_rev + 1;
            tx.execute(
                "UPDATE playlists SET revision = ?3, updated_at_ms = ?4 WHERE owner_id = ?1 AND id = ?2",
                params![&owner_id, &playlist_id, next_rev, now_ms],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            let library_revision = bump_library_revision(&tx, &owner_id, now_ms)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;

            Ok((
                PlaylistDetail {
                    id: playlist_id,
                    name,
                    description,
                    cover_id,
                    track_ids: update.track_ids,
                    revision: next_rev,
                    created_at_ms,
                    updated_at_ms: now_ms,
                },
                library_revision,
            ))
        })
        .await
    }
}

pub(crate) fn load_playlist_detail(
    conn: &Connection,
    owner_id: &str,
    playlist_id: &str,
    failure: RepoError,
) -> Result<Option<PlaylistDetail>, RepoError> {
    let row = conn
        .query_row(
            "SELECT id, name, description, cover_ref, revision, created_at_ms, updated_at_ms
             FROM playlists
             WHERE owner_id = ?1 AND id = ?2",
            params![owner_id, playlist_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )
        .optional()
        .map_err(|_| failure)?;

    let Some((id, name, description, cover_id, revision, created_at_ms, updated_at_ms)) = row
    else {
        return Ok(None);
    };
    let track_ids = load_playlist_track_ids(conn, owner_id, &id, failure)?;
    Ok(Some(PlaylistDetail {
        id,
        name,
        description,
        cover_id,
        track_ids,
        revision,
        created_at_ms,
        updated_at_ms,
    }))
}

pub(crate) fn load_playlist_track_ids(
    conn: &Connection,
    owner_id: &str,
    playlist_id: &str,
    failure: RepoError,
) -> Result<Vec<String>, RepoError> {
    let mut stmt = conn
        .prepare(
            "SELECT track_id
             FROM playlist_tracks
             WHERE owner_id = ?1 AND playlist_id = ?2
             ORDER BY position ASC, track_id ASC",
        )
        .map_err(|_| failure)?;
    let rows = stmt
        .query_map(params![owner_id, playlist_id], |row| row.get(0))
        .map_err(|_| failure)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| failure)
}

fn map_playlist_write_error(error: rusqlite::Error) -> RepoError {
    match error {
        rusqlite::Error::SqliteFailure(sqlite_err, _)
            if sqlite_err.extended_code == ffi::SQLITE_CONSTRAINT_UNIQUE =>
        {
            RepoError::DuplicatePlaylistName
        }
        _ => RepoError::WriteFailed,
    }
}

fn map_playlist_track_error(error: rusqlite::Error) -> RepoError {
    match error {
        rusqlite::Error::SqliteFailure(sqlite_err, _)
            if sqlite_err.extended_code == ffi::SQLITE_CONSTRAINT_FOREIGNKEY =>
        {
            RepoError::MissingTrackReference
        }
        _ => RepoError::WriteFailed,
    }
}
