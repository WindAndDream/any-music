use std::collections::HashSet;

use rusqlite::{OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::{
    domain::cover::{CoverMetadata, StoredCover, ValidatedCoverRetain, ValidatedCoverUpload},
    repository::{
        CoverRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::current_time_ms,
            user_repo::{ensure_active_user, read_active_user},
        },
    },
};

impl CoverRepository for SqliteStore {
    async fn put_cover(
        &self,
        owner_id: String,
        upload: ValidatedCoverUpload,
        max_covers: i64,
        max_total_bytes: i64,
    ) -> Result<CoverMetadata, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let (count, total_bytes): (i64, i64) = tx
                .query_row(
                    "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0)
                     FROM playlist_covers
                     WHERE owner_id = ?1",
                    [&owner_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|_| RepoError::WriteFailed)?;

            let upload_size =
                i64::try_from(upload.data.len()).map_err(|_| RepoError::LimitExceeded)?;
            if count >= max_covers || total_bytes.saturating_add(upload_size) > max_total_bytes {
                return Err(RepoError::LimitExceeded);
            }

            let cover_id = format!("playlist-cover:{}", Uuid::new_v4());
            let mime_type = upload.mime_type.as_str().to_owned();
            tx.execute(
                "INSERT INTO playlist_covers (
                    owner_id, cover_id, mime_type, size_bytes, sha256, data, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    &owner_id,
                    &cover_id,
                    &mime_type,
                    upload_size,
                    &upload.sha256,
                    &upload.data,
                    now_ms,
                ],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(CoverMetadata {
                cover_id,
                mime_type,
                size_bytes: upload.data.len(),
                sha256: upload.sha256,
                created_at_ms: now_ms,
            })
        })
        .await
    }

    async fn get_cover(
        &self,
        owner_id: String,
        cover_id: String,
    ) -> Result<StoredCover, RepoError> {
        self.read(move |conn| {
            read_active_user(conn, &owner_id)?;
            let row = conn
                .query_row(
                    "SELECT mime_type, size_bytes, sha256, data, created_at_ms
                     FROM playlist_covers
                     WHERE owner_id = ?1 AND cover_id = ?2",
                    params![&owner_id, &cover_id],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, Vec<u8>>(3)?,
                            row.get::<_, i64>(4)?,
                        ))
                    },
                )
                .optional()
                .map_err(|_| RepoError::ReadFailed)?
                .ok_or(RepoError::NotFound)?;

            let (mime_type, size_bytes, sha256, data, created_at_ms) = row;
            let expected_size = usize::try_from(size_bytes).map_err(|_| RepoError::ReadFailed)?;
            if data.len() != expected_size {
                return Err(RepoError::ReadFailed);
            }
            Ok(StoredCover {
                metadata: CoverMetadata {
                    cover_id,
                    mime_type,
                    size_bytes: expected_size,
                    sha256,
                    created_at_ms,
                },
                data,
            })
        })
        .await
    }

    async fn delete_cover(&self, owner_id: String, cover_id: String) -> Result<(), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;
            let affected = tx
                .execute(
                    "DELETE FROM playlist_covers WHERE owner_id = ?1 AND cover_id = ?2",
                    params![&owner_id, &cover_id],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            if affected == 0 {
                return Err(RepoError::NotFound);
            }
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(())
        })
        .await
    }

    async fn retain_covers(
        &self,
        owner_id: String,
        retain: ValidatedCoverRetain,
    ) -> Result<usize, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            // Preserve covers explicitly kept by the caller AND covers still referenced by committed playlists.
            let mut keep: HashSet<String> = retain.cover_ids.into_iter().collect();
            {
                let mut stmt = tx
                    .prepare(
                        "SELECT cover_ref FROM playlists
                         WHERE owner_id = ?1 AND cover_ref IS NOT NULL",
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map([&owner_id], |row| row.get::<_, String>(0))
                    .map_err(|_| RepoError::WriteFailed)?;
                for row in rows {
                    keep.insert(row.map_err(|_| RepoError::WriteFailed)?);
                }
            }

            let existing_ids: Vec<String> = {
                let mut stmt = tx
                    .prepare("SELECT cover_id FROM playlist_covers WHERE owner_id = ?1")
                    .map_err(|_| RepoError::WriteFailed)?;
                let rows = stmt
                    .query_map([&owner_id], |row| row.get::<_, String>(0))
                    .map_err(|_| RepoError::WriteFailed)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(|_| RepoError::WriteFailed)?
            };

            let mut removed = 0usize;
            {
                let mut delete_stmt = tx
                    .prepare("DELETE FROM playlist_covers WHERE owner_id = ?1 AND cover_id = ?2")
                    .map_err(|_| RepoError::WriteFailed)?;
                for id in existing_ids {
                    if !keep.contains(&id) {
                        removed += delete_stmt
                            .execute(params![&owner_id, &id])
                            .map_err(|_| RepoError::WriteFailed)?;
                    }
                }
            }

            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(removed)
        })
        .await
    }
}
