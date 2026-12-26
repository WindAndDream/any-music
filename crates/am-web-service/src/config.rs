use std::{
    env, fs, io,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    time::Duration,
};

use tokio::net::TcpListener;

pub const DEFAULT_PORT: u16 = 8787;
pub const DEFAULT_PORT_FALLBACK_SPAN: u16 = 20;
pub(crate) const DEFAULT_READ_POOL_SIZE: usize = 4;
pub(crate) const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const STORE_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const BODY_READ_TIMEOUT: Duration = Duration::from_secs(15);
pub(crate) const PLAYLIST_BODY_LIMIT_BYTES: usize = 4096;
pub(crate) const PLAYLIST_ORDER_BODY_LIMIT_BYTES: usize = 128 * 1024;
pub(crate) const PLAYLIST_TRACKS_BODY_LIMIT_BYTES: usize = 256 * 1024;
pub(crate) const TRACK_BODY_LIMIT_BYTES: usize = 64 * 1024;
pub(crate) const HISTORY_BODY_LIMIT_BYTES: usize = 8 * 1024;
pub(crate) const NAMESPACE_BODY_LIMIT_BYTES: usize = 256 * 1024;
pub(crate) const LIBRARY_IMPORT_BODY_LIMIT_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const COVER_BODY_LIMIT_BYTES: usize = 512 * 1024;
pub(crate) const COVER_RETAIN_BODY_LIMIT_BYTES: usize = 128 * 1024;
pub(crate) const ACCOUNT_BODY_LIMIT_BYTES: usize = 16 * 1024;
pub(crate) const ACCOUNT_HTTP_BODY_LIMIT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortPreference {
    /// Used when `AM_WEB_PORT` is unset: tries `start..start+span` sequentially when
    /// ports are unavailable, then falls back to an OS-assigned port (`0`).
    DefaultWithFallback { start: u16, span: u16 },
    /// Used when `AM_WEB_PORT` is explicitly set. Non-zero binds strictly without
    /// shifting; `0` asks the OS for any available ephemeral port.
    Explicit(u16),
}

impl PortPreference {
    pub fn from_env_value(value: Option<&str>) -> Result<Self, io::Error> {
        match value.map(str::trim).filter(|raw| !raw.is_empty()) {
            None => Ok(Self::DefaultWithFallback {
                start: DEFAULT_PORT,
                span: DEFAULT_PORT_FALLBACK_SPAN,
            }),
            Some(raw) => raw
                .parse::<u16>()
                .map(Self::Explicit)
                .map_err(|_| io::Error::other("Invalid AM_WEB_PORT.")),
        }
    }
}

pub struct RemoteServerConfig {
    pub bind: IpAddr,
    pub port: PortPreference,
    pub issuer: String,
    pub audience: String,
    pub public_key: Vec<u8>,
    pub bindings: Vec<u8>,
    pub database: PathBuf,
    pub credential_key_file: Option<PathBuf>,
    pub cors_origins: Vec<String>,
}

pub enum CliCommand {
    Preflight {
        database: PathBuf,
    },
    Local {
        port: PortPreference,
        dist: PathBuf,
        database: PathBuf,
    },
    Server(RemoteServerConfig),
}

impl CliCommand {
    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let args: Vec<_> = env::args_os().skip(1).collect();
        let preflight_path = match args.as_slice() {
            [mode] if mode == "--preflight" => Some(local_database_path()?),
            [mode, database] if mode == "--preflight" => Some(PathBuf::from(database)),
            _ => None,
        };
        if let Some(database) = preflight_path {
            return Ok(Self::Preflight { database });
        }

        let port_env = match env::var("AM_WEB_PORT") {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            Err(_) => return Err(io::Error::other("Invalid AM_WEB_PORT.").into()),
        };
        let port = PortPreference::from_env_value(port_env.as_deref())?;

        if let [mode, dist] = args.as_slice()
            && mode == "--local"
        {
            let (dist, database) = validate_local_paths(Path::new(dist))?;
            return Ok(Self::Local {
                port,
                dist,
                database,
            });
        }
        if !args.is_empty() {
            return Err(io::Error::other(
                "Usage: am-web-service [--local <web-dist> | --preflight [<sqlite-file>]]",
            )
            .into());
        }

        let bind: IpAddr = env::var("AM_WEB_BIND")
            .unwrap_or_else(|_| "127.0.0.1".into())
            .parse()?;
        let issuer = required_env("AM_WEB_AUTH_ISSUER")?;
        let audience = required_env("AM_WEB_AUTH_AUDIENCE")?;
        let public_key = fs::read(required_env("AM_WEB_AUTH_PUBLIC_KEY_FILE")?)?;
        let bindings = fs::read(required_env("AM_WEB_BINDINGS_FILE")?)?;
        let database = PathBuf::from(required_env("AM_WEB_DATABASE_FILE")?);
        let credential_key_file = env::var_os("AM_WEB_CREDENTIAL_KEY_FILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let cors_origins = env::var("AM_WEB_CORS_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .collect();
        Ok(Self::Server(RemoteServerConfig {
            bind,
            port,
            issuer,
            audience,
            public_key,
            bindings,
            database,
            credential_key_file,
            cors_origins,
        }))
    }
}

pub fn local_database_path() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("AM_WEB_DATABASE_FILE").filter(|path| !path.is_empty()) {
        return Ok(path.into());
    }
    let directory = dirs::data_local_dir()
        .ok_or_else(|| io::Error::other("No user data directory. Set AM_WEB_DATABASE_FILE."))?;
    Ok(directory
        .join("any-music")
        .join("web")
        .join("playlists.sqlite3"))
}

fn validate_local_paths(dist: &Path) -> io::Result<(PathBuf, PathBuf)> {
    if !dist.join("index.html").is_file() || !dist.join("assets").is_dir() {
        return Err(io::Error::other(
            "Web build not found. Run pnpm build:web first.",
        ));
    }
    let dist = dist.canonicalize()?;
    let database = local_database_path()?;
    let parent = database
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    if parent.canonicalize()?.starts_with(&dist)
        || database
            .canonicalize()
            .is_ok_and(|path| path.starts_with(&dist))
    {
        return Err(io::Error::other(
            "Keep the SQLite file outside the Web build directory.",
        ));
    }
    Ok((dist, database))
}

fn required_env(name: &str) -> io::Result<String> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| io::Error::other(format!("Missing {name}.")))
}

fn is_port_unavailable(error: &io::Error, port: u16) -> bool {
    match error.kind() {
        io::ErrorKind::AddrInUse => true,
        #[cfg(windows)]
        io::ErrorKind::PermissionDenied if port >= 1024 => true,
        _ => false,
    }
}

pub async fn bind_listener(
    bind: IpAddr,
    preference: PortPreference,
) -> io::Result<(TcpListener, SocketAddr)> {
    match preference {
        PortPreference::Explicit(port) => {
            let listener = TcpListener::bind(SocketAddr::new(bind, port)).await?;
            let addr = listener.local_addr()?;
            Ok((listener, addr))
        }
        PortPreference::DefaultWithFallback { start, span } => {
            for offset in 0..span {
                let Some(candidate) = start.checked_add(offset) else {
                    break;
                };
                if candidate == 0 {
                    continue;
                }
                match TcpListener::bind(SocketAddr::new(bind, candidate)).await {
                    Ok(listener) => {
                        let addr = listener.local_addr()?;
                        return Ok((listener, addr));
                    }
                    Err(error) if is_port_unavailable(&error, candidate) => continue,
                    Err(error) => return Err(error),
                }
            }
            let listener = TcpListener::bind(SocketAddr::new(bind, 0)).await?;
            let addr = listener.local_addr()?;
            Ok((listener, addr))
        }
    }
}
