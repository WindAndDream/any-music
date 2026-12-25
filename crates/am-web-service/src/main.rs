use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
};

use am_web_service::{
    IdentityResolver, SqliteStore,
    config::{CliCommand, RemoteServerConfig},
    inspect_local_playlists, local_workbench_router, playlist_router,
};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match CliCommand::from_env()? {
        CliCommand::Preflight { database } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&inspect_local_playlists(&database))?
            );
            Ok(())
        }
        CliCommand::Local {
            port,
            dist,
            database,
        } => run_local(port, &dist, &database).await,
        CliCommand::Server(config) => run_remote(config).await,
    }
}

async fn run_remote(config: RemoteServerConfig) -> Result<(), Box<dyn std::error::Error>> {
    let identity = IdentityResolver::new(
        &config.issuer,
        &config.audience,
        &config.public_key,
        &config.bindings,
    )
    .map_err(io::Error::other)?;
    let store = open_database(&config.database)?;
    let listener = TcpListener::bind(SocketAddr::new(config.bind, config.port)).await?;
    println!("Any Music Web playlist service is listening.");
    let router = playlist_router(identity, store);
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn run_local(
    port: u16,
    dist: &std::path::Path,
    database: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let store = open_database(database)?;
    println!("Any Music Web is available at http://127.0.0.1:{port}/");
    let router = local_workbench_router(port, dist, store);
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

fn open_database(database: &std::path::Path) -> io::Result<SqliteStore> {
    SqliteStore::open(database)
        .map_err(|_| io::Error::other("Cannot open the Web playlist database."))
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
