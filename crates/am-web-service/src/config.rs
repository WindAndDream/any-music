use std::{
    env,
    ffi::OsString,
    fs, io,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    time::Duration,
};

use tokio::net::TcpListener;

use crate::local_runtime::BrowserOpenTarget;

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

const CLI_USAGE: &str = "Usage: am-web-service [--local <web-dist> | --local-api] [--userscript <file>] [--open-web | --open-userscript] | --stop | --preflight [<sqlite-file>]";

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalServerConfig {
    pub port: PortPreference,
    pub dist: Option<PathBuf>,
    pub userscript: Option<PathBuf>,
    pub database: PathBuf,
    pub open_web: bool,
    pub open_userscript: bool,
}

impl LocalServerConfig {
    pub fn browser_open_target(&self) -> Option<BrowserOpenTarget> {
        if self.open_web {
            Some(BrowserOpenTarget::Web)
        } else if self.open_userscript {
            Some(BrowserOpenTarget::Userscript)
        } else {
            None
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
    Preflight { database: PathBuf },
    Local(LocalServerConfig),
    Stop { database: PathBuf },
    Server(RemoteServerConfig),
}

impl CliCommand {
    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let args: Vec<OsString> = env::args_os().skip(1).collect();
        let port_env = match env::var("AM_WEB_PORT") {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            Err(_) => return Err(io::Error::other("Invalid AM_WEB_PORT.").into()),
        };
        if args.is_empty() {
            let port = PortPreference::from_env_value(port_env.as_deref())?;
            return Ok(Self::Server(RemoteServerConfig::from_env(port)?));
        }
        Self::parse_non_remote_args(&args, port_env.as_deref(), None)
    }

    /// Parses CLI arguments for `--preflight`, `--stop`, `--local`, and `--local-api`.
    /// Passing `database_override` overrides `local_database_path()` for deterministic tests.
    pub fn parse_non_remote_args(
        args: &[OsString],
        port_env: Option<&str>,
        database_override: Option<&Path>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if args.is_empty() {
            return Err(io::Error::other(CLI_USAGE).into());
        }

        let resolve_default_database = || -> io::Result<PathBuf> {
            match database_override {
                Some(path) => Ok(path.to_path_buf()),
                None => local_database_path(),
            }
        };

        match args {
            [mode] if mode == "--preflight" => {
                return Ok(Self::Preflight {
                    database: resolve_default_database()?,
                });
            }
            [mode, database] if mode == "--preflight" => {
                return Ok(Self::Preflight {
                    database: PathBuf::from(database),
                });
            }
            [mode] if mode == "--stop" => {
                return Ok(Self::Stop {
                    database: resolve_default_database()?,
                });
            }
            _ => {}
        }

        let port = PortPreference::from_env_value(port_env)?;
        let mut dist_arg: Option<PathBuf> = None;
        let mut local_api = false;
        let mut userscript_arg: Option<PathBuf> = None;
        let mut open_web = false;
        let mut open_userscript = false;

        let mut index = 0;
        while index < args.len() {
            let arg = &args[index];
            if arg == "--local" {
                if dist_arg.is_some() || local_api {
                    return Err(io::Error::other(CLI_USAGE).into());
                }
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err(io::Error::other(CLI_USAGE).into());
                };
                dist_arg = Some(PathBuf::from(value));
            } else if arg == "--local-api" {
                if dist_arg.is_some() || local_api {
                    return Err(io::Error::other(CLI_USAGE).into());
                }
                local_api = true;
            } else if arg == "--userscript" {
                if userscript_arg.is_some() {
                    return Err(io::Error::other(CLI_USAGE).into());
                }
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err(io::Error::other(CLI_USAGE).into());
                };
                userscript_arg = Some(PathBuf::from(value));
            } else if arg == "--open-web" {
                open_web = true;
            } else if arg == "--open-userscript" {
                open_userscript = true;
            } else {
                return Err(io::Error::other(CLI_USAGE).into());
            }
            index += 1;
        }

        if dist_arg.is_none() && !local_api {
            return Err(io::Error::other(CLI_USAGE).into());
        }
        if open_web && open_userscript {
            return Err(
                io::Error::other("Cannot combine --open-web and --open-userscript.").into(),
            );
        }
        if open_web && dist_arg.is_none() {
            return Err(io::Error::other("--open-web requires --local <web-dist>.").into());
        }
        if open_userscript && userscript_arg.is_none() {
            return Err(io::Error::other("--open-userscript requires --userscript <file>.").into());
        }

        let default_database = resolve_default_database()?;
        let (dist, database) = match dist_arg {
            Some(dist_path) => {
                let (canonical_dist, db) = validate_local_paths(&dist_path, default_database)?;
                (Some(canonical_dist), db)
            }
            None => {
                ensure_database_parent(&default_database)?;
                (None, default_database)
            }
        };
        let userscript = match userscript_arg {
            Some(path) => Some(validate_userscript_path(&path)?),
            None => None,
        };

        Ok(Self::Local(LocalServerConfig {
            port,
            dist,
            userscript,
            database,
            open_web,
            open_userscript,
        }))
    }
}

impl RemoteServerConfig {
    fn from_env(port: PortPreference) -> Result<Self, Box<dyn std::error::Error>> {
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
        Ok(Self {
            bind,
            port,
            issuer,
            audience,
            public_key,
            bindings,
            database,
            credential_key_file,
            cors_origins,
        })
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

fn ensure_database_parent(database: &Path) -> io::Result<PathBuf> {
    let parent = database
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    parent.canonicalize()
}

fn validate_local_paths(dist: &Path, database: PathBuf) -> io::Result<(PathBuf, PathBuf)> {
    if !dist.join("index.html").is_file() || !dist.join("assets").is_dir() {
        return Err(io::Error::other(
            "Web build not found. Run pnpm build:web first.",
        ));
    }
    let dist = dist.canonicalize()?;
    let canonical_parent = ensure_database_parent(&database)?;
    if canonical_parent.starts_with(&dist)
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

fn validate_userscript_path(path: &Path) -> io::Result<PathBuf> {
    if !path.is_file() {
        return Err(io::Error::other("Userscript file not found."));
    }
    path.canonicalize()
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
