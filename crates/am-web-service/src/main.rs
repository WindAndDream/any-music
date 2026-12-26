use std::{io, net::Ipv4Addr};

use am_web_service::{
    CredentialVault, IdentityResolver, ServiceRuntimeOptions, SqliteStore,
    config::{CliCommand, PortPreference, RemoteServerConfig, bind_listener},
    inspect_local_playlists, local_workbench_router_with_options, playlist_router_with_options,
};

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
    let vault = match &config.credential_key_file {
        Some(path) => Some(CredentialVault::load_key_file(path)?),
        None => None,
    };
    let (listener, addr) = bind_listener(config.bind, config.port).await?;
    if let PortPreference::DefaultWithFallback { start, .. } = config.port
        && addr.port() != start
    {
        eprintln!("Port {start} is unavailable; switched to http://{addr}/.");
    }
    println!("Any Music backend service is listening on http://{addr}/.");
    let router = playlist_router_with_options(
        identity,
        store,
        ServiceRuntimeOptions {
            vault,
            cors_origins: config.cors_origins,
            ..Default::default()
        },
    );
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn run_local(
    port: PortPreference,
    dist: &std::path::Path,
    database: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let (listener, addr) = bind_listener(Ipv4Addr::LOCALHOST.into(), port).await?;
    let actual_port = addr.port();
    let store = open_database(database)?;
    if let PortPreference::DefaultWithFallback { start, .. } = port
        && actual_port != start
    {
        eprintln!("Port {start} is unavailable; switched to http://127.0.0.1:{actual_port}/.");
    }
    println!("Any Music local backend is available at http://127.0.0.1:{actual_port}/");
    let router = local_workbench_router_with_options(
        actual_port,
        dist,
        store,
        ServiceRuntimeOptions::default(),
    );
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

fn open_database(database: &std::path::Path) -> io::Result<SqliteStore> {
    SqliteStore::open(database)
        .map_err(|_| io::Error::other("Cannot open the Any Music SQLite database."))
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
