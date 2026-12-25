use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use uuid::Uuid;

use crate::{
    domain::account::{
        AccountStatusUpdate, SourceAccount, SourceAccountState, ValidatedAccountPatch,
        ValidatedNewAccount,
    },
    repository::{
        AccountRepository, RepoError,
        sqlite::{
            SqliteStore,
            migrations::current_time_ms,
            user_repo::{ensure_active_user, read_active_user},
        },
    },
};

fn map_account_row(row: &Row<'_>) -> rusqlite::Result<SourceAccount> {
    Ok(SourceAccount {
        id: row.get(0)?,
        platform_id: row.get(1)?,
        name: row.get(2)?,
        platform_user_id: row.get(3)?,
        platform_nickname: row.get(4)?,
        enabled: row.get::<_, i64>(5)? != 0,
        authentication: row.get(6)?,
        state: SourceAccountState {
            login: row.get(7)?,
            verification: row.get(8)?,
            connection: row.get(9)?,
        },
        status: row.get(10)?,
        user_agent: row.get(11)?,
        pending: row.get::<_, i64>(12)? != 0,
        created_at_ms: row.get(13)?,
        updated_at_ms: row.get(14)?,
    })
}

const SELECT_ACCOUNT_COLUMNS: &str = "id, platform_id, name, platform_user_id, platform_nickname,
    enabled, authentication, login_state, verification_state, connection_state,
    status, user_agent, pending, created_at_ms, updated_at_ms";

fn fetch_account(
    conn: &Connection,
    owner_id: &str,
    account_id: &str,
) -> Result<Option<SourceAccount>, RepoError> {
    conn.query_row(
        &format!(
            "SELECT {SELECT_ACCOUNT_COLUMNS}
             FROM source_accounts
             WHERE owner_id = ?1 AND id = ?2"
        ),
        params![owner_id, account_id],
        map_account_row,
    )
    .optional()
    .map_err(|_| RepoError::ReadFailed)
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(ffi, _)
            if ffi.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                || ffi.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    )
}

impl AccountRepository for SqliteStore {
    async fn list_accounts(&self, owner_id: String) -> Result<Vec<SourceAccount>, RepoError> {
        self.read(move |conn| {
            if read_active_user(conn, &owner_id)?.is_none() {
                return Ok(Vec::new());
            }
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {SELECT_ACCOUNT_COLUMNS}
                     FROM source_accounts
                     WHERE owner_id = ?1
                     ORDER BY created_at_ms ASC, id ASC"
                ))
                .map_err(|_| RepoError::ReadFailed)?;
            let rows = stmt
                .query_map([&owner_id], map_account_row)
                .map_err(|_| RepoError::ReadFailed)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| RepoError::ReadFailed)?;
            Ok(rows)
        })
        .await
    }

    async fn get_account(
        &self,
        owner_id: String,
        account_id: String,
    ) -> Result<SourceAccount, RepoError> {
        self.read(move |conn| {
            if read_active_user(conn, &owner_id)?.is_none() {
                return Err(RepoError::NotFound);
            }
            fetch_account(conn, &owner_id, &account_id)?.ok_or(RepoError::NotFound)
        })
        .await
    }

    async fn create_account(
        &self,
        owner_id: String,
        account: ValidatedNewAccount,
        max_accounts: i64,
    ) -> Result<SourceAccount, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            let count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM source_accounts WHERE owner_id = ?1",
                    [&owner_id],
                    |row| row.get(0),
                )
                .map_err(|_| RepoError::ReadFailed)?;
            if count >= max_accounts {
                return Err(RepoError::LimitExceeded);
            }

            let id = Uuid::new_v4().to_string();
            let inserted = tx.execute(
                "INSERT INTO source_accounts (
                    owner_id, id, platform_id, name, name_normalized,
                    platform_user_id, platform_nickname, enabled, authentication,
                    login_state, verification_state, connection_state, status,
                    user_agent, pending, created_at_ms, updated_at_ms
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5,
                    NULL, NULL, 1, 'credential',
                    'signed-out', 'not-required', 'unknown', 'signed-out',
                    ?6, ?7, ?8, ?8
                 )",
                params![
                    owner_id,
                    id,
                    account.platform.as_str(),
                    account.name,
                    account.name_normalized,
                    account.user_agent,
                    i64::from(account.pending),
                    now_ms,
                ],
            );
            if let Err(error) = inserted {
                return Err(if is_unique_violation(&error) {
                    RepoError::DuplicateAccountName
                } else {
                    RepoError::WriteFailed
                });
            }

            let created = fetch_account(&tx, &owner_id, &id)?.ok_or(RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(created)
        })
        .await
    }

    async fn update_account(
        &self,
        owner_id: String,
        account_id: String,
        patch: ValidatedAccountPatch,
    ) -> Result<SourceAccount, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing =
                fetch_account(&tx, &owner_id, &account_id)?.ok_or(RepoError::NotFound)?;
            let (next_name, next_name_normalized) = match patch.name {
                Some((name, key)) => (name, key),
                None => (
                    existing.name.clone(),
                    crate::domain::normalization::normalize_playlist_name_key(&existing.name),
                ),
            };
            let next_enabled = patch.enabled.unwrap_or(existing.enabled);

            let updated = tx.execute(
                "UPDATE source_accounts
                 SET name = ?3, name_normalized = ?4, enabled = ?5, updated_at_ms = ?6
                 WHERE owner_id = ?1 AND id = ?2",
                params![
                    owner_id,
                    account_id,
                    next_name,
                    next_name_normalized,
                    i64::from(next_enabled),
                    now_ms,
                ],
            );
            if let Err(error) = updated {
                return Err(if is_unique_violation(&error) {
                    RepoError::DuplicateAccountName
                } else {
                    RepoError::WriteFailed
                });
            }

            let result =
                fetch_account(&tx, &owner_id, &account_id)?.ok_or(RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(result)
        })
        .await
    }

    async fn delete_account(&self, owner_id: String, account_id: String) -> Result<(), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            let removed = tx
                .execute(
                    "DELETE FROM source_accounts WHERE owner_id = ?1 AND id = ?2",
                    params![owner_id, account_id],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            if removed == 0 {
                return Err(RepoError::NotFound);
            }
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(())
        })
        .await
    }

    async fn load_account_credentials(
        &self,
        owner_id: String,
        account_id: String,
    ) -> Result<Option<Vec<u8>>, RepoError> {
        self.read(move |conn| {
            if read_active_user(conn, &owner_id)?.is_none() {
                return Ok(None);
            }
            conn.query_row(
                "SELECT ciphertext
                 FROM source_account_credentials
                 WHERE owner_id = ?1 AND account_id = ?2",
                params![owner_id, account_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| RepoError::ReadFailed)
        })
        .await
    }

    async fn save_account_credentials(
        &self,
        owner_id: String,
        account_id: String,
        ciphertext: Vec<u8>,
    ) -> Result<(), RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            if fetch_account(&tx, &owner_id, &account_id)?.is_none() {
                return Err(RepoError::NotFound);
            }
            tx.execute(
                "INSERT INTO source_account_credentials (owner_id, account_id, ciphertext, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (owner_id, account_id) DO UPDATE SET
                     ciphertext = excluded.ciphertext,
                     updated_at_ms = excluded.updated_at_ms",
                params![owner_id, account_id, ciphertext, now_ms],
            )
            .map_err(|_| RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(())
        })
        .await
    }

    async fn commit_account_login(
        &self,
        owner_id: String,
        account_id: String,
        platform_user_id: String,
        platform_nickname: Option<String>,
        ciphertext: Vec<u8>,
    ) -> Result<SourceAccount, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            let existing = fetch_account(&tx, &owner_id, &account_id)?.ok_or(RepoError::NotFound)?;
            if let Some(bound) = existing.platform_user_id.as_deref()
                && bound != platform_user_id
            {
                return Err(RepoError::DuplicateAccountIdentity);
            }

            let updated = tx.execute(
                "UPDATE source_accounts
                 SET platform_user_id = ?3,
                     platform_nickname = COALESCE(?4, platform_nickname),
                     authentication = 'credential',
                     login_state = 'signed-in',
                     verification_state = 'not-required',
                     connection_state = 'available',
                     status = 'ready',
                     pending = 0,
                     updated_at_ms = ?5
                 WHERE owner_id = ?1 AND id = ?2",
                params![
                    owner_id,
                    account_id,
                    platform_user_id,
                    platform_nickname,
                    now_ms,
                ],
            );
            if let Err(error) = updated {
                return Err(if is_unique_violation(&error) {
                    RepoError::DuplicateAccountIdentity
                } else {
                    RepoError::WriteFailed
                });
            }

            tx.execute(
                "INSERT INTO source_account_credentials (owner_id, account_id, ciphertext, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (owner_id, account_id) DO UPDATE SET
                     ciphertext = excluded.ciphertext,
                     updated_at_ms = excluded.updated_at_ms",
                params![owner_id, account_id, ciphertext, now_ms],
            )
            .map_err(|_| RepoError::WriteFailed)?;

            let result =
                fetch_account(&tx, &owner_id, &account_id)?.ok_or(RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(result)
        })
        .await
    }

    async fn update_account_status(
        &self,
        owner_id: String,
        account_id: String,
        update: AccountStatusUpdate,
    ) -> Result<SourceAccount, RepoError> {
        self.write(move |conn| {
            let now_ms = current_time_ms().map_err(|_| RepoError::WriteFailed)?;
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| RepoError::WriteFailed)?;
            ensure_active_user(&tx, &owner_id, now_ms)?;

            let updated = tx
                .execute(
                    "UPDATE source_accounts
                     SET login_state = ?3,
                         verification_state = ?4,
                         connection_state = ?5,
                         status = ?6,
                         platform_nickname = COALESCE(?7, platform_nickname),
                         updated_at_ms = ?8
                     WHERE owner_id = ?1 AND id = ?2",
                    params![
                        owner_id,
                        account_id,
                        update.login_state,
                        update.verification_state,
                        update.connection_state,
                        update.status,
                        update.platform_nickname,
                        now_ms,
                    ],
                )
                .map_err(|_| RepoError::WriteFailed)?;
            if updated == 0 {
                return Err(RepoError::NotFound);
            }

            let result =
                fetch_account(&tx, &owner_id, &account_id)?.ok_or(RepoError::WriteFailed)?;
            tx.commit().map_err(|_| RepoError::WriteFailed)?;
            Ok(result)
        })
        .await
    }
}
