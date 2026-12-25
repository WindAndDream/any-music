mod account_repo;
mod cover_repo;
mod library_repo;
pub(crate) mod migrations;
mod namespace_repo;
mod playlist_repo;
mod user_repo;

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex},
};

use rusqlite::{Connection, OpenFlags};
use tokio::{
    sync::{Mutex as AsyncMutex, Semaphore},
    time::timeout,
};

use crate::{
    config::{DEFAULT_READ_POOL_SIZE, SQLITE_BUSY_TIMEOUT, STORE_ACQUIRE_TIMEOUT},
    repository::{
        RepoError,
        sqlite::migrations::{CURRENT_SCHEMA_VERSION, run_migrations},
    },
};

#[derive(Clone)]
pub struct SqliteStore {
    inner: Arc<SqliteStoreInner>,
}

struct SqliteStoreInner {
    db_path: Option<PathBuf>,
    is_file_backed: bool,
    writer: Arc<AsyncMutex<Option<Connection>>>,
    read_permits: Arc<Semaphore>,
    readers: StdMutex<Vec<Connection>>,
    _process_lock: Option<File>,
}

impl Drop for SqliteStoreInner {
    fn drop(&mut self) {
        // 1. Close all read-only connections first so no reader pins WAL frames.
        if let Ok(mut readers) = self.readers.lock() {
            readers.clear();
        }
        // 2. Checkpoint and truncate WAL on the writer connection before closing.
        if let Ok(mut guard) = self.writer.try_lock()
            && let Some(writer) = guard.take()
        {
            if self.is_file_backed {
                let _ = writer.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            }
            drop(writer);
        }
        // 3. `_process_lock` drops automatically after all SQLite handles are closed.
    }
}

struct PooledReaderGuard {
    inner: Arc<SqliteStoreInner>,
    conn: Option<Connection>,
}

impl PooledReaderGuard {
    fn conn(&self) -> Result<&Connection, RepoError> {
        self.conn.as_ref().ok_or(RepoError::ReadFailed)
    }
}

impl Drop for PooledReaderGuard {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take()
            && let Ok(mut pool) = self.inner.readers.lock()
        {
            pool.push(conn);
        }
    }
}

impl SqliteStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::open_with_read_pool(path, DEFAULT_READ_POOL_SIZE)
    }

    pub fn open_with_read_pool(path: &Path, read_pool_size: usize) -> rusqlite::Result<Self> {
        let is_file_backed = path != Path::new(":memory:");
        let process_lock = if is_file_backed {
            ensure_private_database_file(path)?;
            Some(acquire_process_lock(path)?)
        } else {
            None
        };

        let mut writer = if is_file_backed {
            Connection::open(path)?
        } else {
            Connection::open_in_memory()?
        };
        configure_connection(&writer)?;

        // Ownership check + schema bootstrap/migration run atomically before altering journal mode.
        run_migrations(&mut writer)?;

        let mut readers = Vec::new();
        if is_file_backed {
            enable_wal_mode(&writer)?;
            let pool_size = read_pool_size.max(1);
            readers.reserve(pool_size);
            for _ in 0..pool_size {
                readers.push(open_read_connection(path)?);
            }
        }

        let permit_count = readers.len();
        Ok(Self {
            inner: Arc::new(SqliteStoreInner {
                db_path: is_file_backed.then(|| path.to_path_buf()),
                is_file_backed,
                writer: Arc::new(AsyncMutex::new(Some(writer))),
                read_permits: Arc::new(Semaphore::new(permit_count)),
                readers: StdMutex::new(readers),
                _process_lock: process_lock,
            }),
        })
    }

    pub fn schema_version(&self) -> i64 {
        CURRENT_SCHEMA_VERSION
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.inner.db_path.as_deref()
    }

    pub(crate) async fn ping(&self) -> Result<(), RepoError> {
        self.read(|conn| {
            let value: i64 = conn
                .query_row("SELECT 1", [], |row| row.get(0))
                .map_err(|_| RepoError::ReadFailed)?;
            if value == 1 {
                Ok(())
            } else {
                Err(RepoError::ReadFailed)
            }
        })
        .await
    }

    pub async fn checkpoint(&self) -> rusqlite::Result<()> {
        if !self.inner.is_file_backed {
            return Ok(());
        }
        self.write(|conn| {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .map_err(|_| RepoError::WriteFailed)
        })
        .await
        .map_err(|_| rusqlite::Error::InvalidQuery)
    }

    pub(crate) async fn read<T, F>(&self, f: F) -> Result<T, RepoError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, RepoError> + Send + 'static,
    {
        if !self.inner.is_file_backed {
            return self
                .write_with_failure(RepoError::ReadFailed, move |conn| f(conn))
                .await;
        }

        let permit = timeout(
            STORE_ACQUIRE_TIMEOUT,
            self.inner.read_permits.clone().acquire_owned(),
        )
        .await
        .map_err(|_| RepoError::Busy)?
        .map_err(|_| RepoError::ReadFailed)?;

        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let conn = {
                let mut pool = inner.readers.lock().map_err(|_| RepoError::ReadFailed)?;
                pool.pop().ok_or(RepoError::ReadFailed)?
            };
            let guard = PooledReaderGuard {
                inner,
                conn: Some(conn),
            };
            f(guard.conn()?)
        })
        .await
        .map_err(|_| RepoError::ReadFailed)?
    }

    pub(crate) async fn write<T, F>(&self, f: F) -> Result<T, RepoError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, RepoError> + Send + 'static,
    {
        self.write_with_failure(RepoError::WriteFailed, f).await
    }

    async fn write_with_failure<T, F>(&self, failure: RepoError, f: F) -> Result<T, RepoError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, RepoError> + Send + 'static,
    {
        let mut guard = timeout(
            STORE_ACQUIRE_TIMEOUT,
            self.inner.writer.clone().lock_owned(),
        )
        .await
        .map_err(|_| RepoError::Busy)?;
        let _keep_alive = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let _keep_alive = _keep_alive;
            let conn = guard.as_mut().ok_or(failure)?;
            f(conn)
        })
        .await
        .map_err(|_| failure)?
    }
}

fn configure_connection(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -8192;",
    )
}

fn enable_wal_mode(conn: &Connection) -> rusqlite::Result<()> {
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(rusqlite::Error::InvalidQuery);
    }
    conn.execute_batch("PRAGMA synchronous = NORMAL;")
}

fn open_read_connection(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    configure_connection(&conn)?;
    conn.execute_batch("PRAGMA query_only = ON;")?;
    Ok(conn)
}

fn lock_file_path(path: &Path) -> PathBuf {
    let mut lock_os = path.as_os_str().to_owned();
    lock_os.push(".lock");
    PathBuf::from(lock_os)
}

fn acquire_process_lock(path: &Path) -> rusqlite::Result<File> {
    let lock_path = lock_file_path(path);
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(&lock_path)
        .map_err(|_| rusqlite::Error::InvalidPath(lock_path.clone()))?;
    file.try_lock().map_err(|_| {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY), None)
    })?;
    Ok(file)
}

fn ensure_private_database_file(path: &Path) -> rusqlite::Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|_| rusqlite::Error::InvalidPath(path.to_path_buf()))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|_| rusqlite::Error::InvalidPath(path.to_path_buf()))?;
    }
    Ok(())
}
