use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::{
    domain::library::DEFAULT_DISPLAY_NAME,
    repository::{RepoError, sqlite::migrations::DEFAULT_HISTORY_LIMIT},
};

#[derive(Debug, Clone)]
pub(crate) struct UserRow {
    pub(crate) display_name: String,
    pub(crate) library_revision: i64,
    pub(crate) history_limit: i64,
}

pub(crate) fn effective_display_name(raw: &str) -> String {
    if raw.trim().is_empty() {
        DEFAULT_DISPLAY_NAME.to_owned()
    } else {
        raw.to_owned()
    }
}

pub(crate) fn read_active_user(
    conn: &Connection,
    owner_id: &str,
) -> Result<Option<UserRow>, RepoError> {
    let row = conn
        .query_row(
            "SELECT display_name, library_revision, history_limit, deleted_at_ms
             FROM users
             WHERE id = ?1",
            [owner_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|_| RepoError::ReadFailed)?;

    match row {
        Some((_, _, _, Some(_))) => Err(RepoError::UserRetired),
        Some((display_name, library_revision, history_limit, None)) => Ok(Some(UserRow {
            display_name,
            library_revision,
            history_limit,
        })),
        None => Ok(None),
    }
}

pub(crate) fn ensure_active_user(
    tx: &Transaction<'_>,
    owner_id: &str,
    now_ms: i64,
) -> Result<UserRow, RepoError> {
    tx.execute(
        "INSERT INTO users (id, display_name, library_revision, history_limit, created_at_ms, updated_at_ms)
         VALUES (?1, '', 1, ?2, ?3, ?3)
         ON CONFLICT (id) DO NOTHING",
        params![owner_id, DEFAULT_HISTORY_LIMIT, now_ms],
    )
    .map_err(|_| RepoError::WriteFailed)?;

    let (display_name, library_revision, history_limit, deleted_at_ms): (
        String,
        i64,
        i64,
        Option<i64>,
    ) = tx
        .query_row(
            "SELECT display_name, library_revision, history_limit, deleted_at_ms
             FROM users
             WHERE id = ?1",
            [owner_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .map_err(|_| RepoError::WriteFailed)?;

    if deleted_at_ms.is_some() {
        return Err(RepoError::UserRetired);
    }

    Ok(UserRow {
        display_name,
        library_revision,
        history_limit,
    })
}

pub(crate) fn bump_library_revision(
    tx: &Transaction<'_>,
    owner_id: &str,
    now_ms: i64,
) -> Result<i64, RepoError> {
    tx.query_row(
        "UPDATE users
         SET library_revision = library_revision + 1, updated_at_ms = ?2
         WHERE id = ?1
         RETURNING library_revision",
        params![owner_id, now_ms],
        |row| row.get(0),
    )
    .map_err(|_| RepoError::WriteFailed)
}

pub(crate) fn trim_playback_history(
    tx: &Transaction<'_>,
    owner_id: &str,
    history_limit: i64,
) -> Result<(), RepoError> {
    tx.execute(
        "DELETE FROM playback_history
         WHERE owner_id = ?1
           AND track_id NOT IN (
               SELECT track_id
               FROM playback_history
               WHERE owner_id = ?1
               ORDER BY updated_at_ms DESC, started_at_ms DESC, track_id ASC
               LIMIT ?2
           )",
        params![owner_id, history_limit],
    )
    .map_err(|_| RepoError::WriteFailed)?;
    Ok(())
}
