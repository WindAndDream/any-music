use std::{
    env, fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};

use am_web_service::{
    IdentityResolver, PlaylistStore, inspect_local_playlists, local_workbench_router,
    playlist_router,
};
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let preflight_path = match args.as_slice() {
        [mode] if mode == "--preflight" => Some(local_database_path()?),
        [mode, database] if mode == "--preflight" => Some(PathBuf::from(database)),
        _ => None,
    };
    if let Some(database) = preflight_path {
        println!(
            "{}",
            serde_json::to_string_pretty(&inspect_local_playlists(&database))?
        );
        return Ok(());
    }
    let port: u16 = env::var("AM_WEB_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse()?;
    if port == 0 {
        return Err(io::Error::other("Invalid AM_WEB_PORT.").into());
    }
    if let [mode, dist] = args.as_slice()
        && mode == "--local"
    {
        return run_local(port, Path::new(dist)).await;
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
    let identity = IdentityResolver::new(
        &required("AM_WEB_AUTH_ISSUER")?,
        &required("AM_WEB_AUTH_AUDIENCE")?,
        &fs::read(required("AM_WEB_AUTH_PUBLIC_KEY_FILE")?)?,
        &fs::read(required("AM_WEB_BINDINGS_FILE")?)?,
    )
    .map_err(io::Error::other)?;
    let store = open_database(Path::new(&required("AM_WEB_DATABASE_FILE")?))?;
    let listener = TcpListener::bind(SocketAddr::new(bind, port)).await?;
    println!("Any Music Web playlist service is listening.");
    axum::serve(listener, playlist_router(identity, store))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn run_local(port: u16, dist: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !dist.join("index.html").is_file()
        || !dist.join("remote.html").is_file()
        || !dist.join("assets").is_dir()
    {
        return Err(io::Error::other("Web build not found. Run pnpm build:web first.").into());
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
        return Err(
            io::Error::other("Keep the SQLite file outside the Web build directory.").into(),
        );
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let store = open_database(&database)?;
    println!("Any Music Web is available at http://127.0.0.1:{port}/");
    axum::serve(listener, local_workbench_router(port, &dist, store))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

fn local_database_path() -> io::Result<PathBuf> {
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

fn open_database(database: &Path) -> io::Result<PlaylistStore> {
    #[cfg(unix)]
    if database != Path::new(":memory:") {
        use std::os::unix::fs::OpenOptionsExt;

        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(database)?;
    }
    PlaylistStore::open(database)
        .map_err(|_| io::Error::other("Cannot open the Web playlist database."))
}

fn required(name: &str) -> io::Result<String> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| io::Error::other(format!("Missing {name}.")))
}

async fn shutdown() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
