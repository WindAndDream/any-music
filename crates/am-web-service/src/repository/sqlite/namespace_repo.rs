use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::Value;

use crate::{
    domain::library::{
        NamespaceEntry, NamespaceListItem, NamespaceListResult, ValidatedNamespacePut,
    },
    repository::{
        NamespaceRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::current_time_ms,
            user_repo::{ensure_active_user, read_active_user},
        },
    },
};

impl NamespaceRepository for SqliteStore {
    async fn list_namespace(
        &self,
        owner_id: String,
        namespace: String,
    ) -> Result<NamespaceListResult, RepoError> {
        self.read(move |conn| {
            read_active_user(conn, &owner_id)?;
            let mut stmt = conn
                .prepare(
                    "SELECT key, value_json, revision, updated_at_ms
                     FROM user_kv_namespaces
                     WHERE owner_id = ?1 AND namespace = ?2
                     ORDER BY key ASC",
                )
                .map_err(|_| RepoError::ReadFailed)?;
            let rows = stmt
                .query_map(params![&owner_id, &namespace], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .map_err(|_| RepoError::ReadFailed)?;
            let mut entries = Vec::new();
            for row in rows {
                let (key, value_json, revision, updated_at_ms) =
                    row.map_err(|_| RepoError::ReadFailed)?;
                let value: Value =
                    serde_json::from_str(&value_json).map_err(|_| RepoError::ReadFailed)?;
                entries.push(NamespaceListItem {
                    key,
                    value,
                    revision,
                    updated_at_ms,
                });
            }
            Ok(NamespaceListResult { namespace, entries })
        })
        .await
    }

    async fn get_namespace_entry(
        &self,
        owner_id: String,
        namespace: String,
        key: String,
    ) -> Result<NamespaceEntry, RepoError> {
        self.read(move |conn| {
            read_active_user(conn, &owner_id)?;
            let row = conn
                .query_row(
                    "SELECT value_json, revision, updated_at_ms
                     FROM user_kv_namespaces
                     WHERE owner_id = ?1 AND namespace = ?2 AND key = ?3",
                    params![&owner_id, &namespace, &key],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    },
                )
                .optional()
                .map_err(|_| RepoError::ReadFailed)?
                .ok_or(RepoError::NotFound)?;

            let (value_json, revision, updated_at_ms) = row;
            let value: Value =
                serde_json::from_str(&value_json).map_err(|_| RepoError::ReadFailed)?;
            Ok(NamespaceEntry {
                namespace,
                key,
                value,
                revision,
                updated_at_ms,
            })
        })
        .await
    }

    async fn put_namespace_entry(
        &self,
        owner_id: String,
        put: ValidatedNamespacePut,
        max_keys: i64,
    ) -> Result<NamespaceEntry, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing_rev: Option<i64> = tx
                .query_row(
                    "SELECT revision
                     FROM user_kv_namespaces
                     WHERE owner_id = ?1 AND namespace = ?2 AND key = ?3",
                    params![&owner_id, &put.namespace, &put.key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|_| RepoError::WriteFailed)?;

            if let Some(expected) = put.expected_revision {
                let matches = match (expected, existing_rev) {
                    (0, None) => true,
                    (exp, Some(cur)) if exp > 0 && exp == cur => true,
                    _ => false,
                };
                if !matches {
                    return Err(RepoError::RevisionConflict);
                }
            }

            let next_rev = match existing_rev {
                None => {
                    let count: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM user_kv_namespaces WHERE owner_id = ?1",
                            [&owner_id],
                            |row| row.get(0),
                        )
                        .map_err(|_| RepoError::WriteFailed)?;
                    if count >= max_keys {
                        return Err(RepoError::LimitExceeded);
                    }
                    tx.execute(
                        "INSERT INTO user_kv_namespaces (
                            owner_id, namespace, key, value_json, revision, updated_at_ms
                         ) VALUES (?1, ?2, ?3, ?4, 1, ?5)",
                        params![&owner_id, &put.namespace, &put.key, &put.value_json, now_ms],
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                    1
                }
                Some(cur_rev) => {
                    let rev = cur_rev + 1;
                    tx.execute(
                        "UPDATE user_kv_namespaces
                         SET value_json = ?4, revision = ?5, updated_at_ms = ?6
                         WHERE owner_id = ?1 AND namespace = ?2 AND key = ?3",
                        params![
                            &owner_id,
                            &put.namespace,
                            &put.key,
                            &put.value_json,
                            rev,
                            now_ms,
                        ],
                    )
                    .map_err(|_| RepoError::WriteFailed)?;
                    rev
                }
            };

            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(NamespaceEntry {
                namespace: put.namespace,
                key: put.key,
                value: put.value,
                revision: next_rev,
                updated_at_ms: now_ms,
            })
        })
        .await
    }

    async fn delete_namespace_entry(
        &self,
        owner_id: String,
        namespace: String,
        key: String,
        expected_revision: Option<i64>,
    ) -> Result<(), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;

            ensure_active_user(&tx, &owner_id, now_ms)?;

            let current_rev: i64 = tx
                .query_row(
                    "SELECT revision
                     FROM user_kv_namespaces
                     WHERE owner_id = ?1 AND namespace = ?2 AND key = ?3",
                    params![&owner_id, &namespace, &key],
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
                "DELETE FROM user_kv_namespaces
                 WHERE owner_id = ?1 AND namespace = ?2 AND key = ?3",
                params![&owner_id, &namespace, &key],
            )
            .map_err(|_| RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(())
        })
        .await
    }
}
