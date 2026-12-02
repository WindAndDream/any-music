use std::{
    env, fs, io,
    net::{IpAddr, SocketAddr},
    path::Path,
};

use am_web_service::{IdentityResolver, PlaylistStore, playlist_router};
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind: IpAddr = env::var("AM_WEB_BIND")
        .unwrap_or_else(|_| "127.0.0.1".into())
        .parse()?;
    let port: u16 = env::var("AM_WEB_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse()?;
    if port == 0 {
        return Err(io::Error::other("Invalid AM_WEB_PORT.").into());
    }
    let identity = IdentityResolver::new(
        &required("AM_WEB_AUTH_ISSUER")?,
        &required("AM_WEB_AUTH_AUDIENCE")?,
        &fs::read(required("AM_WEB_AUTH_PUBLIC_KEY_FILE")?)?,
        &fs::read(required("AM_WEB_BINDINGS_FILE")?)?,
    )
    .map_err(io::Error::other)?;
    let database = required("AM_WEB_DATABASE_FILE")?;
    let database = Path::new(&database);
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
    let store = PlaylistStore::open(database)
        .map_err(|_| io::Error::other("Cannot open the Web playlist database."))?;
    let listener = TcpListener::bind(SocketAddr::new(bind, port)).await?;
    println!("Any Music Web playlist service is listening.");
    axum::serve(listener, playlist_router(identity, store))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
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
