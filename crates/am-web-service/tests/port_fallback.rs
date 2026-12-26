use std::{
    io,
    net::{IpAddr, Ipv4Addr},
};

use am_web_service::{
    SqliteStore,
    config::{DEFAULT_PORT, DEFAULT_PORT_FALLBACK_SPAN, PortPreference, bind_listener},
    local_workbench_router,
};
use axum::http::{StatusCode, header};
use tempfile::tempdir;
use tokio::net::TcpListener;

/// Reserve a contiguous block of `count` free loopback ports so tests stay
/// deterministic without colliding with real services on `8787`.
async fn reserve_contiguous_ports(count: u16) -> Vec<TcpListener> {
    for _ in 0..64 {
        let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let base = probe.local_addr().unwrap().port();
        if base > u16::MAX - count {
            continue;
        }
        let mut reserved = vec![probe];
        let mut ok = true;
        for offset in 1..count {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, base + offset)).await {
                Ok(listener) => reserved.push(listener),
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return reserved;
        }
    }
    panic!("unable to reserve {count} contiguous loopback ports for test");
}

#[test]
fn port_preference_parses_default_explicit_and_ephemeral_values() {
    assert_eq!(
        PortPreference::from_env_value(None).unwrap(),
        PortPreference::DefaultWithFallback {
            start: DEFAULT_PORT,
            span: DEFAULT_PORT_FALLBACK_SPAN,
        }
    );
    assert_eq!(
        PortPreference::from_env_value(Some("  ")).unwrap(),
        PortPreference::DefaultWithFallback {
            start: DEFAULT_PORT,
            span: DEFAULT_PORT_FALLBACK_SPAN,
        }
    );
    assert_eq!(
        PortPreference::from_env_value(Some("9001")).unwrap(),
        PortPreference::Explicit(9001)
    );
    assert_eq!(
        PortPreference::from_env_value(Some("0")).unwrap(),
        PortPreference::Explicit(0)
    );
    assert!(PortPreference::from_env_value(Some("not-a-port")).is_err());
}

#[tokio::test]
async fn default_port_shifts_sequentially_when_occupied() {
    let mut reserved = reserve_contiguous_ports(3).await;
    let base_port = reserved[0].local_addr().unwrap().port();
    // Keep base_port and base_port + 1 occupied; release base_port + 2.
    let free = reserved.pop().unwrap();
    let expected_port = free.local_addr().unwrap().port();
    assert_eq!(expected_port, base_port + 2);
    drop(free);

    let (_listener, bound_addr) = bind_listener(
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        PortPreference::DefaultWithFallback {
            start: base_port,
            span: 5,
        },
    )
    .await
    .unwrap();

    assert_eq!(bound_addr.port(), expected_port);
    drop(reserved);
}

#[tokio::test]
async fn default_port_falls_back_to_ephemeral_port_when_window_is_full() {
    let reserved = reserve_contiguous_ports(3).await;
    let base_port = reserved[0].local_addr().unwrap().port();

    let (_listener, bound_addr) = bind_listener(
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        PortPreference::DefaultWithFallback {
            start: base_port,
            span: 3,
        },
    )
    .await
    .unwrap();

    assert_ne!(bound_addr.port(), 0);
    assert!(
        bound_addr.port() < base_port || bound_addr.port() >= base_port + 3,
        "expected an OS-assigned port outside the occupied window"
    );
    drop(reserved);
}

#[tokio::test]
async fn explicit_nonzero_port_stays_strict_and_explicit_zero_uses_ephemeral_port() {
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let busy_port = occupied.local_addr().unwrap().port();

    let err = bind_listener(
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        PortPreference::Explicit(busy_port),
    )
    .await
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AddrInUse);

    let (_ephemeral, addr) =
        bind_listener(IpAddr::V4(Ipv4Addr::LOCALHOST), PortPreference::Explicit(0))
            .await
            .unwrap();
    assert_ne!(addr.port(), 0);
    drop(occupied);
}

#[tokio::test]
async fn local_router_validates_host_header_against_shifted_bound_port() {
    let mut reserved = reserve_contiguous_ports(2).await;
    let base_port = reserved[0].local_addr().unwrap().port();
    let free = reserved.pop().unwrap();
    let shifted_port = free.local_addr().unwrap().port();
    drop(free);

    let (listener, addr) = bind_listener(
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        PortPreference::DefaultWithFallback {
            start: base_port,
            span: 2,
        },
    )
    .await
    .unwrap();
    assert_eq!(addr.port(), shifted_port);

    let dir = tempdir().unwrap();
    let dist = dir.path().join("dist");
    std::fs::create_dir_all(dist.join("assets")).unwrap();
    std::fs::write(dist.join("index.html"), "<!doctype html>").unwrap();
    let db = dir.path().join("playlists.sqlite3");

    let app = local_workbench_router(addr.port(), &dist, SqliteStore::open(&db).unwrap());
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let ok_response = client
        .get(format!("http://127.0.0.1:{shifted_port}/api/v1/health"))
        .header(header::HOST, format!("127.0.0.1:{shifted_port}"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(ok_response.status(), StatusCode::OK);

    // Requests spoofing the old occupied port in Host must be rejected.
    let bad_response = client
        .get(format!("http://127.0.0.1:{shifted_port}/api/v1/health"))
        .header(header::HOST, format!("127.0.0.1:{base_port}"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_response.status(), StatusCode::FORBIDDEN);

    server.abort();
    drop(reserved);
}
