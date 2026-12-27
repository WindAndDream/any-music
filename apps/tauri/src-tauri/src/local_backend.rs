//! In-process managed `am-web-service` loopback backend for desktop and mobile runtimes.
use std::{
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use am_web_service::{
    ServiceRuntimeOptions, SqliteStore,
    config::{DEFAULT_PORT, DEFAULT_PORT_FALLBACK_SPAN, PortPreference, bind_listener},
    local_api_router_with_options,
};
use serde::Serialize;
use tokio::{
    sync::{Mutex as AsyncMutex, oneshot},
    task::JoinHandle,
};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

// Wired to Tauri IPC commands (`start_local_backend`, `stop_local_backend`,
// `local_backend_status`) in step 2.2.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalBackendStatus {
    pub(crate) running: bool,
    pub(crate) url: Option<String>,
    pub(crate) port: Option<u16>,
    pub(crate) last_error: Option<String>,
}

impl LocalBackendStatus {
    fn stopped(last_error: Option<String>) -> Self {
        Self {
            running: false,
            url: None,
            port: None,
            last_error,
        }
    }

    fn from_running(instance: &RunningInstance) -> Self {
        Self {
            running: true,
            url: Some(instance.url.clone()),
            port: Some(instance.port),
            last_error: None,
        }
    }
}

struct RunningInstance {
    generation: u64,
    url: String,
    port: u16,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct BackendState {
    next_generation: u64,
    running: Option<RunningInstance>,
    last_error: Option<String>,
}

/// Manages an optional in-process `am-web-service` Axum server bound to `127.0.0.1`.
///
/// The server is never started eagerly at app boot; callers start or stop it
/// explicitly so cloud-only users pay zero runtime or disk-lock overhead.
pub(crate) struct LocalBackendManager {
    database_path: PathBuf,
    port_preference: PortPreference,
    lifecycle_lock: AsyncMutex<()>,
    inner: Arc<StdMutex<BackendState>>,
}

/// Resolves the SQLite database path for the embedded local backend.
///
/// Desktop shares the standard local service path (`AM_WEB_DATABASE_FILE` or the OS
/// local data directory `any-music/web/playlists.sqlite3`) so desktop, Web, and
/// Userscript share one library, falling back to `app_local_data_dir` when unavailable.
/// Mobile always stores the database inside Tauri's sandboxed `app_local_data_dir`.
pub(crate) fn default_database_path(app_local_data_dir: &Path) -> PathBuf {
    #[cfg(desktop)]
    if let Ok(path) = am_web_service::config::local_database_path() {
        return path;
    }
    app_local_data_dir.join("web").join("playlists.sqlite3")
}

impl LocalBackendManager {
    pub(crate) fn for_app_dir(app_local_data_dir: &Path) -> Self {
        Self::new(default_database_path(app_local_data_dir))
    }

    pub(crate) fn new(database_path: PathBuf) -> Self {
        Self {
            database_path,
            port_preference: PortPreference::DefaultWithFallback {
                start: DEFAULT_PORT,
                span: DEFAULT_PORT_FALLBACK_SPAN,
            },
            lifecycle_lock: AsyncMutex::new(()),
            inner: Arc::new(StdMutex::new(BackendState::default())),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_port_preference(
        database_path: PathBuf,
        port_preference: PortPreference,
    ) -> Self {
        Self {
            database_path,
            port_preference,
            lifecycle_lock: AsyncMutex::new(()),
            inner: Arc::new(StdMutex::new(BackendState::default())),
        }
    }

    // Wired to `local_backend_status` IPC command in step 2.2.
    #[allow(dead_code)]
    pub(crate) fn status(&self) -> LocalBackendStatus {
        let Ok(state) = self.inner.lock() else {
            return LocalBackendStatus::stopped(Some("本地后端状态锁不可用。".into()));
        };
        match &state.running {
            Some(instance)
                if !instance
                    .join_handle
                    .as_ref()
                    .is_some_and(JoinHandle::is_finished) =>
            {
                LocalBackendStatus::from_running(instance)
            }
            _ => LocalBackendStatus::stopped(state.last_error.clone()),
        }
    }

    // Wired to `start_local_backend` IPC command in step 2.2.
    #[allow(dead_code)]
    pub(crate) async fn start(&self) -> Result<LocalBackendStatus, String> {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let stale_handle = {
            let mut state = self
                .inner
                .lock()
                .map_err(|_| "本地后端状态锁不可用。".to_owned())?;
            if let Some(instance) = &state.running {
                if !instance
                    .join_handle
                    .as_ref()
                    .is_some_and(JoinHandle::is_finished)
                {
                    return Ok(LocalBackendStatus::from_running(instance));
                }
                state
                    .running
                    .take()
                    .and_then(|mut dead| dead.join_handle.take())
            } else {
                None
            }
        };
        if let Some(handle) = stale_handle {
            let _ = handle.await;
        }

        let db_path = self.database_path.clone();
        let store = match tokio::task::spawn_blocking(move || SqliteStore::open(&db_path)).await {
            Ok(Ok(store)) => store,
            Ok(Err(error)) => {
                let message = classify_sqlite_open_error(&error);
                self.record_error(message.clone());
                return Err(message);
            }
            Err(_) => {
                let message = "无法打开本地后端数据库。".to_owned();
                self.record_error(message.clone());
                return Err(message);
            }
        };

        let (listener, addr) =
            match bind_listener(Ipv4Addr::LOCALHOST.into(), self.port_preference).await {
                Ok(bound) => bound,
                Err(_) => {
                    drop(store);
                    let message = "无法绑定本机回环端口以启动本地后端。".to_owned();
                    self.record_error(message.clone());
                    return Err(message);
                }
            };

        let port = addr.port();
        let url = format!("http://127.0.0.1:{port}");
        let router = local_api_router_with_options(port, store, ServiceRuntimeOptions::default());
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let (generation, status) = {
            let mut state = self
                .inner
                .lock()
                .map_err(|_| "本地后端状态锁不可用。".to_owned())?;
            state.next_generation = state.next_generation.wrapping_add(1).max(1);
            let generation = state.next_generation;
            state.last_error = None;
            let instance = RunningInstance {
                generation,
                url,
                port,
                shutdown_tx: Some(shutdown_tx),
                join_handle: None,
            };
            let status = LocalBackendStatus::from_running(&instance);
            state.running = Some(instance);
            (generation, status)
        };

        let inner_for_task = Arc::clone(&self.inner);
        let join_handle = tokio::spawn(async move {
            let serve_result = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
            if let Ok(mut state) = inner_for_task.lock()
                && state
                    .running
                    .as_ref()
                    .is_some_and(|instance| instance.generation == generation)
            {
                state.running = None;
                if serve_result.is_err() {
                    state.last_error = Some("本地后端服务异常退出。".into());
                }
            }
        });

        if let Ok(mut state) = self.inner.lock()
            && let Some(instance) = state.running.as_mut()
            && instance.generation == generation
        {
            instance.join_handle = Some(join_handle);
        }

        Ok(status)
    }

    pub(crate) async fn stop(&self) -> LocalBackendStatus {
        let _lifecycle = self.lifecycle_lock.lock().await;

        let running = {
            let Ok(mut state) = self.inner.lock() else {
                return LocalBackendStatus::stopped(Some("本地后端状态锁不可用。".into()));
            };
            state.last_error = None;
            state.running.take()
        };

        if let Some(mut instance) = running {
            if let Some(tx) = instance.shutdown_tx.take() {
                let _ = tx.send(());
            }
            if let Some(mut handle) = instance.join_handle.take()
                && tokio::time::timeout(SHUTDOWN_TIMEOUT, &mut handle)
                    .await
                    .is_err()
            {
                handle.abort();
                let _ = handle.await;
            }
        }

        LocalBackendStatus::stopped(None)
    }

    fn record_error(&self, message: String) {
        if let Ok(mut state) = self.inner.lock() {
            state.last_error = Some(message);
        }
    }
}

impl Drop for LocalBackendManager {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.lock()
            && let Some(mut instance) = state.running.take()
            && let Some(tx) = instance.shutdown_tx.take()
        {
            let _ = tx.send(());
        }
    }
}

fn classify_sqlite_open_error(error: &rusqlite::Error) -> String {
    if matches!(
        error,
        rusqlite::Error::SqliteFailure(ffi_err, _)
            if ffi_err.code == rusqlite::ErrorCode::DatabaseBusy
    ) {
        return "本地后端数据库已被另一个运行中的实例占用。".into();
    }
    "无法打开本地后端数据库。".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tokio::net::TcpListener;

    fn temp_db_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "any-music-local-backend-{label}-{}",
            uuid::Uuid::new_v4()
        ))
    }

    fn loopback_client() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .expect("loopback reqwest client")
    }

    #[tokio::test]
    async fn start_serves_local_api_with_tauri_cors_and_stop_releases_lock_and_port() {
        let dir = temp_db_dir("lifecycle");
        let db_path = dir.join("web").join("playlists.sqlite3");
        let manager =
            LocalBackendManager::with_port_preference(db_path.clone(), PortPreference::Explicit(0));

        assert_eq!(
            manager.status(),
            LocalBackendStatus {
                running: false,
                url: None,
                port: None,
                last_error: None,
            }
        );

        let started = manager.start().await.expect("start local backend");
        assert!(started.running);
        let port = started.port.expect("bound port");
        let url = started.url.clone().expect("bound url");
        assert_eq!(url, format!("http://127.0.0.1:{port}"));
        assert_eq!(manager.status(), started);

        // Idempotent second start returns the same instance.
        let second = manager.start().await.expect("idempotent start");
        assert_eq!(second, started);

        let client = loopback_client();
        let health = client
            .get(format!("{url}/api/v1/health"))
            .send()
            .await
            .expect("health request");
        assert_eq!(health.status(), reqwest::StatusCode::OK);
        let health_json: serde_json::Value = health.json().await.expect("health json");
        assert_eq!(health_json["status"], "ok");
        assert_eq!(health_json["mode"], "local-service");

        // Tauri renderer origin + header is accepted on API routes and receives CORS headers.
        let library = client
            .get(format!("{url}/api/v1/library"))
            .header("x-any-music-client", "tauri")
            .header("origin", "http://tauri.localhost")
            .send()
            .await
            .expect("library request");
        assert_eq!(library.status(), reqwest::StatusCode::OK);
        assert_eq!(
            library
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://tauri.localhost")
        );

        // API-only router does not serve static Web assets.
        let root = client
            .get(format!("{url}/"))
            .send()
            .await
            .expect("root request");
        assert_eq!(root.status(), reqwest::StatusCode::NOT_FOUND);

        // Graceful shutdown stops the listener and releases `<db>.lock`.
        let stopped = manager.stop().await;
        assert!(!stopped.running);
        assert_eq!(stopped.url, None);
        assert_eq!(stopped.port, None);
        assert_eq!(manager.status(), stopped);

        assert!(
            client
                .get(format!("{url}/api/v1/health"))
                .send()
                .await
                .is_err(),
            "stopped server must stop accepting connections"
        );

        // Verify SQLite process lock was released and restart works cleanly on the same file.
        let direct_store = SqliteStore::open(&db_path).expect("reopen sqlite after stop");
        drop(direct_store);

        let restarted = manager.start().await.expect("restart after stop");
        assert!(restarted.running);
        let _ = manager.stop().await;
        // Idempotent second stop.
        let stopped_again = manager.stop().await;
        assert!(!stopped_again.running);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn start_falls_back_when_preferred_port_is_occupied() {
        let dir = temp_db_dir("port-fallback");
        let db_path = dir.join("playlists.sqlite3");

        let occupant = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .expect("occupant listener");
        let busy_port = occupant.local_addr().expect("occupant addr").port();

        let manager = LocalBackendManager::with_port_preference(
            db_path,
            PortPreference::DefaultWithFallback {
                start: busy_port,
                span: 4,
            },
        );

        let started = manager.start().await.expect("start with fallback port");
        let bound_port = started.port.expect("bound port");
        assert_ne!(bound_port, busy_port);

        let client = loopback_client();
        let health = client
            .get(format!("http://127.0.0.1:{bound_port}/api/v1/health"))
            .send()
            .await
            .expect("health on shifted port");
        assert_eq!(health.status(), reqwest::StatusCode::OK);

        let _ = manager.stop().await;
        drop(occupant);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn concurrent_starts_serialize_and_share_one_instance() {
        let dir = temp_db_dir("concurrent");
        let db_path = dir.join("playlists.sqlite3");
        let manager = Arc::new(LocalBackendManager::with_port_preference(
            db_path,
            PortPreference::Explicit(0),
        ));

        let m1 = Arc::clone(&manager);
        let m2 = Arc::clone(&manager);
        let (r1, r2) = tokio::join!(m1.start(), m2.start());
        let s1 = r1.expect("first start");
        let s2 = r2.expect("second start");
        assert_eq!(s1, s2);
        assert!(s1.running);

        let _ = manager.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn start_reports_busy_error_when_database_is_locked_by_another_instance() {
        let dir = temp_db_dir("busy");
        let db_path = dir.join("playlists.sqlite3");
        let external_holder = SqliteStore::open(&db_path).expect("external sqlite holder");

        let manager =
            LocalBackendManager::with_port_preference(db_path, PortPreference::Explicit(0));

        let error = manager
            .start()
            .await
            .expect_err("start must fail when another instance holds sqlite lock");
        assert!(
            error.contains("占用"),
            "expected busy error message, got: {error}"
        );
        assert!(
            !error.contains(dir.to_string_lossy().as_ref()),
            "error must not leak local filesystem paths"
        );
        let status = manager.status();
        assert!(!status.running);
        assert_eq!(status.last_error.as_deref(), Some(error.as_str()));

        drop(external_holder);

        let recovered = manager.start().await.expect("start after lock release");
        assert!(recovered.running);
        assert_eq!(recovered.last_error, None);

        let _ = manager.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
