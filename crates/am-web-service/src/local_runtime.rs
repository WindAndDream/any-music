use std::{
    fs::{self, File, OpenOptions},
    future::Future,
    io::{self, Write},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::time::sleep;
use url::Url;

use crate::{
    SqliteStore,
    config::{LocalServerConfig, PortPreference, bind_listener},
    http::{
        LocalControl, LocalStatusPayload, STOP_TOKEN_HEADER, ServiceRuntimeOptions,
        local_api_router_with_options, local_workbench_router_with_options,
    },
};

const RUNTIME_STATE_FILENAME: &str = "local-runtime.json";
const STARTUP_LOCK_FILENAME: &str = "local-runtime.lock";
const STARTUP_LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_WAIT_TIMEOUT: Duration = Duration::from_secs(5);
const LOOPBACK_PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalRuntimeState {
    pub pid: u32,
    pub port: u16,
    pub url: String,
    pub instance_id: String,
    pub stop_token: String,
    pub serves_web: bool,
    pub serves_userscript: bool,
    pub started_at_ms: u64,
}

impl std::fmt::Debug for LocalRuntimeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalRuntimeState")
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("url", &self.url)
            .field("instance_id", &self.instance_id)
            .field("stop_token", &"[redacted]")
            .field("serves_web", &self.serves_web)
            .field("serves_userscript", &self.serves_userscript)
            .field("started_at_ms", &self.started_at_ms)
            .finish()
    }
}

impl LocalRuntimeState {
    pub fn is_valid(&self) -> bool {
        self.pid > 0
            && self.port > 0
            && self.url == format!("http://127.0.0.1:{}", self.port)
            && !self.instance_id.is_empty()
            && !self.stop_token.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserOpenTarget {
    Web,
    Userscript,
}

impl BrowserOpenTarget {
    pub fn url_for_origin(self, origin: &str) -> String {
        let trimmed = origin.trim_end_matches('/');
        match self {
            Self::Web => format!("{trimmed}/"),
            Self::Userscript => format!("{trimmed}/setup/userscript"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalLaunchOutcome {
    Reused { url: String, pid: u32 },
    Started { url: String, pid: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopOutcome {
    Stopped { url: String, pid: u32 },
    NotRunning,
}

pub fn local_runtime_state_path(database: &Path) -> PathBuf {
    database_parent(database).join(RUNTIME_STATE_FILENAME)
}

pub fn local_startup_lock_path(database: &Path) -> PathBuf {
    database_parent(database).join(STARTUP_LOCK_FILENAME)
}

fn database_parent(database: &Path) -> &Path {
    database
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub fn read_runtime_state(path: &Path) -> io::Result<Option<LocalRuntimeState>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let Ok(state) = serde_json::from_slice::<LocalRuntimeState>(&bytes) else {
        return Ok(None);
    };
    if !state.is_valid() {
        return Ok(None);
    }
    Ok(Some(state))
}

pub fn write_runtime_state_atomic(path: &Path, state: &LocalRuntimeState) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;

    let payload = serde_json::to_vec_pretty(state)
        .map_err(|_| io::Error::other("Cannot serialize local runtime state."))?;
    let tmp_path = parent.join(format!(".local-runtime.{}.tmp", state.instance_id));

    let write_result = (|| -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp_path)?;
        file.write_all(&payload)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_result
}

fn remove_runtime_state_if_matches(path: &Path, instance_id: &str) {
    if let Ok(Some(current)) = read_runtime_state(path)
        && current.instance_id == instance_id
    {
        let _ = fs::remove_file(path);
    }
}

struct RuntimeStateGuard {
    path: PathBuf,
    instance_id: String,
}

impl RuntimeStateGuard {
    fn new(path: PathBuf, instance_id: String) -> Self {
        Self { path, instance_id }
    }
}

impl Drop for RuntimeStateGuard {
    fn drop(&mut self) {
        remove_runtime_state_if_matches(&self.path, &self.instance_id);
    }
}

struct StartupLock {
    _file: File,
}

impl StartupLock {
    async fn acquire(lock_path: &Path, timeout: Duration) -> io::Result<Self> {
        if let Some(parent) = lock_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(lock_path)?;
        let deadline = Instant::now() + timeout;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(fs::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "Timed out waiting for another Any Music local backend startup to finish.",
                        ));
                    }
                    sleep(POLL_INTERVAL).await;
                }
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
        }
    }
}

fn loopback_http_client() -> io::Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(LOOPBACK_PROBE_TIMEOUT)
        .build()
        .map_err(|_| io::Error::other("Cannot initialize local loopback HTTP client."))
}

pub async fn probe_running_instance(
    client: &reqwest::Client,
    state: &LocalRuntimeState,
) -> Option<LocalStatusPayload> {
    if !state.is_valid() {
        return None;
    }
    let response = client
        .get(format!("{}/_local/status", state.url))
        .header(STOP_TOKEN_HEADER, &state.stop_token)
        .send()
        .await
        .ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    let payload: LocalStatusPayload = response.json().await.ok()?;
    if payload.status == "ok"
        && payload.instance_id == state.instance_id
        && payload.pid == state.pid
    {
        Some(payload)
    } else {
        None
    }
}

async fn stop_instance_and_wait(
    client: &reqwest::Client,
    state: &LocalRuntimeState,
    state_path: &Path,
) -> io::Result<StopOutcome> {
    let response = client
        .post(format!("{}/_local/shutdown", state.url))
        .header(STOP_TOKEN_HEADER, &state.stop_token)
        .send()
        .await;

    match response {
        Ok(resp) if resp.status() == reqwest::StatusCode::OK => {
            let deadline = Instant::now() + SHUTDOWN_WAIT_TIMEOUT;
            loop {
                let state_still_matches = read_runtime_state(state_path)
                    .ok()
                    .flatten()
                    .is_some_and(|current| current.instance_id == state.instance_id);
                let still_alive = probe_running_instance(client, state).await.is_some();
                if !state_still_matches && !still_alive {
                    return Ok(StopOutcome::Stopped {
                        url: state.url.clone(),
                        pid: state.pid,
                    });
                }
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "Timed out waiting for the Any Music local backend to stop.",
                    ));
                }
                sleep(POLL_INTERVAL).await;
            }
        }
        Ok(_) | Err(_) => {
            if probe_running_instance(client, state).await.is_none() {
                remove_runtime_state_if_matches(state_path, &state.instance_id);
                Ok(StopOutcome::NotRunning)
            } else {
                Err(io::Error::other(
                    "Running local backend rejected the stop request.",
                ))
            }
        }
    }
}

pub async fn stop_local_service(database: &Path) -> io::Result<StopOutcome> {
    let lock_path = local_startup_lock_path(database);
    let state_path = local_runtime_state_path(database);
    let _startup_lock = StartupLock::acquire(&lock_path, STARTUP_LOCK_TIMEOUT).await?;

    let Some(state) = read_runtime_state(&state_path)? else {
        // Remove any corrupt or empty leftover file so subsequent launches stay clean.
        if state_path.exists() {
            let _ = fs::remove_file(&state_path);
        }
        return Ok(StopOutcome::NotRunning);
    };

    let client = loopback_http_client()?;
    stop_instance_and_wait(&client, &state, &state_path).await
}

pub fn validate_loopback_browser_url(raw_url: &str) -> io::Result<()> {
    let parsed = Url::parse(raw_url)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Invalid local browser URL."))?;
    if parsed.scheme() != "http"
        || parsed.host_str() != Some("127.0.0.1")
        || parsed.port().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Browser auto-open only accepts local 127.0.0.1 HTTP URLs.",
        ));
    }
    if !parsed
        .path()
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Local browser URL contains unsupported characters.",
        ));
    }
    Ok(())
}

pub fn browser_open_command(url: &str) -> io::Result<Command> {
    validate_loopback_browser_url(url)?;
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW);
        cmd
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("open");
        cmd.arg(url);
        cmd
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(url);
        cmd
    };

    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

pub fn open_url_in_browser(url: &str) -> io::Result<()> {
    browser_open_command(url)?.spawn().map(|_| ())
}

pub async fn run_local_service<Fut>(
    config: &LocalServerConfig,
    external_shutdown: Fut,
) -> Result<LocalLaunchOutcome, Box<dyn std::error::Error>>
where
    Fut: Future<Output = ()> + Send + 'static,
{
    run_local_service_with_opener(config, external_shutdown, |url| open_url_in_browser(&url)).await
}

pub async fn run_local_service_with_opener<Fut, F>(
    config: &LocalServerConfig,
    external_shutdown: Fut,
    opener: F,
) -> Result<LocalLaunchOutcome, Box<dyn std::error::Error>>
where
    Fut: Future<Output = ()> + Send + 'static,
    F: Fn(String) -> io::Result<()> + Send + Sync + 'static,
{
    let lock_path = local_startup_lock_path(&config.database);
    let state_path = local_runtime_state_path(&config.database);
    let startup_lock = StartupLock::acquire(&lock_path, STARTUP_LOCK_TIMEOUT).await?;
    let client = loopback_http_client()?;

    if let Some(existing) = read_runtime_state(&state_path)? {
        if let Some(live) = probe_running_instance(&client, &existing).await {
            let needs_web = config.dist.is_some();
            let needs_userscript = config.userscript.is_some();
            let port_compatible =
                !matches!(config.port, PortPreference::Explicit(p) if p != 0 && p != existing.port);
            if (!needs_web || live.serves_web)
                && (!needs_userscript || live.serves_userscript)
                && port_compatible
            {
                drop(startup_lock);
                println!(
                    "Any Music local backend is already running at {}/",
                    existing.url
                );
                let _ = io::stdout().flush();
                if let Some(target) = config.browser_open_target() {
                    let target_url = target.url_for_origin(&existing.url);
                    if let Err(error) = opener(target_url.clone()) {
                        eprintln!(
                            "Could not open browser automatically ({error}). Open {target_url} manually."
                        );
                    }
                }
                return Ok(LocalLaunchOutcome::Reused {
                    url: existing.url,
                    pid: existing.pid,
                });
            }

            // Existing instance lacks a newly requested capability (e.g. --local-api -> --local)
            // or runs on a different explicitly requested port; gracefully replace it.
            stop_instance_and_wait(&client, &existing, &state_path).await?;
        } else {
            remove_runtime_state_if_matches(&state_path, &existing.instance_id);
        }
    }

    let (listener, addr) = bind_listener(Ipv4Addr::LOCALHOST.into(), config.port).await?;
    let actual_port = addr.port();
    let origin = format!("http://127.0.0.1:{actual_port}");
    let store = SqliteStore::open(&config.database)
        .map_err(|_| io::Error::other("Cannot open the Any Music SQLite database."))?;

    let serves_web = config.dist.is_some();
    let serves_userscript = config.userscript.is_some();
    let (control, control_shutdown_rx) = LocalControl::new(serves_web, serves_userscript);

    let options = ServiceRuntimeOptions {
        userscript_path: config.userscript.clone(),
        local_control: Some(control.clone()),
        ..Default::default()
    };
    let router = match &config.dist {
        Some(dist) => local_workbench_router_with_options(actual_port, dist, store, options),
        None => local_api_router_with_options(actual_port, store, options),
    };

    let started_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let runtime_state = LocalRuntimeState {
        pid: control.pid(),
        port: actual_port,
        url: origin.clone(),
        instance_id: control.instance_id().to_owned(),
        stop_token: control.stop_token().to_owned(),
        serves_web,
        serves_userscript,
        started_at_ms,
    };
    write_runtime_state_atomic(&state_path, &runtime_state)?;
    let state_guard = RuntimeStateGuard::new(state_path, control.instance_id().to_owned());
    drop(startup_lock);

    if let PortPreference::DefaultWithFallback { start, .. } = config.port
        && actual_port != start
    {
        eprintln!("Port {start} is unavailable; switched to {origin}/.");
    }
    println!("Any Music local backend is available at {origin}/");
    let _ = io::stdout().flush();

    if let Some(target) = config.browser_open_target() {
        let target_url = target.url_for_origin(&origin);
        tokio::spawn(async move {
            tokio::task::yield_now().await;
            let url_for_log = target_url.clone();
            let result = tokio::task::spawn_blocking(move || opener(target_url)).await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    eprintln!(
                        "Could not open browser automatically ({error}). Open {url_for_log} manually."
                    );
                }
                Err(_) => {
                    eprintln!("Could not open browser automatically. Open {url_for_log} manually.");
                }
            }
        });
    }

    let serve_result = axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = external_shutdown => {}
                _ = control_shutdown_rx => {}
            }
        })
        .await;

    // `router` (and the SqliteStore inside it) have already been dropped when `axum::serve` returns,
    // so SQLite WAL checkpoint and `<db>.lock` release complete before removing `local-runtime.json`.
    drop(state_guard);
    serve_result?;

    Ok(LocalLaunchOutcome::Started {
        url: origin,
        pid: control.pid(),
    })
}
