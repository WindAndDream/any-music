use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader},
    net::Ipv4Addr,
    process::{Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use am_web_service::{
    IdentityResolver, LocalControl, STOP_TOKEN_HEADER, ServiceRuntimeOptions, SqliteStore,
    config::{CliCommand, LocalServerConfig, PortPreference},
    local_api_router_with_options,
    local_runtime::{
        BrowserOpenTarget, LocalLaunchOutcome, LocalRuntimeState, StopOutcome,
        browser_open_command, local_runtime_state_path, read_runtime_state,
        run_local_service_with_opener, stop_local_service, validate_loopback_browser_url,
        write_runtime_state_atomic,
    },
    playlist_router_with_options,
};
use pkcs8::{EncodePublicKey, LineEnding};
use reqwest::{Client, StatusCode, header, redirect::Policy};
use rsa::{Generate, PrivateKey};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot, time::sleep};

const SAMPLE_USERSCRIPT: &str = r#"// ==UserScript==
// @name         Any Music
// @version      0.3.2
// @match        *://*/*
// ==/UserScript==
console.log("synthetic-userscript-1-2");
"#;

fn os_args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn create_fake_dist(root: &std::path::Path) -> std::path::PathBuf {
    let dist = root.join("dist");
    fs::create_dir_all(dist.join("assets")).unwrap();
    fs::write(dist.join("index.html"), "<!doctype html><title>Web</title>").unwrap();
    dist
}

fn create_fake_userscript(root: &std::path::Path) -> std::path::PathBuf {
    let script = root.join("any-music.user.js");
    fs::write(&script, SAMPLE_USERSCRIPT).unwrap();
    script
}

fn loopback_client() -> Client {
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap()
}

fn remote_identity() -> IdentityResolver {
    static PUBLIC_PEM: OnceLock<String> = OnceLock::new();
    let public_pem = PUBLIC_PEM.get_or_init(|| {
        PrivateKey::generate()
            .to_public_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap()
    });
    let bindings = json!([{
        "subject": "alice",
        "localUserId": "local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee",
        "permissions": ["library:read"]
    }]);
    IdentityResolver::new(
        "https://identity.example.test",
        "any-music-web",
        public_pem.as_bytes(),
        &bindings.to_string().into_bytes(),
    )
    .unwrap()
}

async fn wait_for_runtime_state(
    state_path: &std::path::Path,
    expected_web: bool,
    expected_userscript: bool,
) -> LocalRuntimeState {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(Some(state)) = read_runtime_state(state_path)
            && state.serves_web == expected_web
            && state.serves_userscript == expected_userscript
        {
            return state;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for runtime state at {}",
            state_path.display()
        );
        sleep(Duration::from_millis(25)).await;
    }
}

#[test]
fn cli_parser_supports_portable_flags_and_rejects_invalid_combinations() {
    let dir = tempdir().unwrap();
    let dist = create_fake_dist(dir.path());
    let script = create_fake_userscript(dir.path());
    let db = dir.path().join("data").join("playlists.sqlite3");

    let dist_str = dist.to_str().unwrap();
    let script_str = script.to_str().unwrap();

    // --local-api standalone
    match CliCommand::parse_non_remote_args(&os_args(&["--local-api"]), Some("0"), Some(&db))
        .unwrap()
    {
        CliCommand::Local(cfg) => {
            assert_eq!(cfg.port, PortPreference::Explicit(0));
            assert!(cfg.dist.is_none());
            assert!(cfg.userscript.is_none());
            assert_eq!(cfg.browser_open_target(), None);
        }
        _ => panic!("expected Local command"),
    }

    // --local + --userscript + --open-web in any order
    match CliCommand::parse_non_remote_args(
        &os_args(&[
            "--open-web",
            "--userscript",
            script_str,
            "--local",
            dist_str,
        ]),
        None,
        Some(&db),
    )
    .unwrap()
    {
        CliCommand::Local(cfg) => {
            assert_eq!(
                cfg.dist.as_deref(),
                Some(dist.canonicalize().unwrap().as_path())
            );
            assert_eq!(
                cfg.userscript.as_deref(),
                Some(script.canonicalize().unwrap().as_path())
            );
            assert_eq!(cfg.browser_open_target(), Some(BrowserOpenTarget::Web));
        }
        _ => panic!("expected Local command"),
    }

    // --local-api + --userscript + --open-userscript
    match CliCommand::parse_non_remote_args(
        &os_args(&[
            "--local-api",
            "--userscript",
            script_str,
            "--open-userscript",
        ]),
        Some("9123"),
        Some(&db),
    )
    .unwrap()
    {
        CliCommand::Local(cfg) => {
            assert_eq!(cfg.port, PortPreference::Explicit(9123));
            assert!(cfg.dist.is_none());
            assert_eq!(
                cfg.userscript.as_deref(),
                Some(script.canonicalize().unwrap().as_path())
            );
            assert_eq!(
                cfg.browser_open_target(),
                Some(BrowserOpenTarget::Userscript)
            );
        }
        _ => panic!("expected Local command"),
    }

    // --stop ignores invalid AM_WEB_PORT
    match CliCommand::parse_non_remote_args(&os_args(&["--stop"]), Some("not-a-port"), Some(&db))
        .unwrap()
    {
        CliCommand::Stop { database } => assert_eq!(database, db),
        _ => panic!("expected Stop command"),
    }

    // Invalid combinations
    let invalid_cases = vec![
        os_args(&["--local", dist_str, "--local-api"]),
        os_args(&["--local-api", "--open-web"]),
        os_args(&["--local", dist_str, "--open-userscript"]),
        os_args(&[
            "--local",
            dist_str,
            "--userscript",
            script_str,
            "--open-web",
            "--open-userscript",
        ]),
        os_args(&["--local-api", "--userscript"]),
        os_args(&["--local-api", "--unknown-flag"]),
        os_args(&["--stop", "--local-api"]),
        os_args(&["--userscript", script_str]),
    ];
    for args in invalid_cases {
        assert!(
            CliCommand::parse_non_remote_args(&args, None, Some(&db)).is_err(),
            "expected error for args: {args:?}"
        );
    }

    // Missing userscript file fails fast
    let missing = dir.path().join("missing.user.js");
    assert!(
        CliCommand::parse_non_remote_args(
            &os_args(&["--local-api", "--userscript", missing.to_str().unwrap()]),
            None,
            Some(&db),
        )
        .is_err()
    );

    // SQLite inside dist is rejected
    let bad_db = dist.join("playlists.sqlite3");
    assert!(
        CliCommand::parse_non_remote_args(&os_args(&["--local", dist_str]), None, Some(&bad_db))
            .is_err()
    );
}

#[test]
fn browser_opener_validates_strict_loopback_urls_without_launching_browser() {
    assert!(validate_loopback_browser_url("http://127.0.0.1:8787/").is_ok());
    assert!(validate_loopback_browser_url("http://127.0.0.1:8788/setup/userscript").is_ok());

    for bad in [
        "https://127.0.0.1:8787/",
        "http://example.com:8787/",
        "http://127.0.0.1/",
        "http://127.0.0.1:8787/?cmd=1",
        "http://127.0.0.1:8787/#frag",
        "http://127.0.0.1:8787/&calc",
        "file:///C:/Windows/System32/cmd.exe",
    ] {
        assert!(
            validate_loopback_browser_url(bad).is_err(),
            "expected rejection for {bad}"
        );
        assert!(browser_open_command(bad).is_err());
    }

    let command = browser_open_command("http://127.0.0.1:8787/setup/userscript").unwrap();
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.iter()
            .any(|arg| arg == "http://127.0.0.1:8787/setup/userscript")
    );
}

#[tokio::test]
async fn local_control_routes_require_token_reject_browser_headers_and_stay_hidden_remotely() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("control.sqlite3");
    let (control, shutdown_rx) = LocalControl::new(false, true);

    // Debug output redacts stop_token.
    let debug_text = format!("{control:?}");
    assert!(!debug_text.contains(control.stop_token()));
    assert!(debug_text.contains("[redacted]"));

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://127.0.0.1:{port}");

    let app = local_api_router_with_options(
        port,
        SqliteStore::open(&db).unwrap(),
        ServiceRuntimeOptions {
            local_control: Some(control.clone()),
            ..Default::default()
        },
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await
            .unwrap();
    });

    let client = loopback_client();

    // Missing or invalid token -> 403
    assert_eq!(
        client
            .get(format!("{origin}/_local/status"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        client
            .get(format!("{origin}/_local/status"))
            .header(STOP_TOKEN_HEADER, "wrong-token")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // Browser Origin / Sec-Fetch-Site headers are rejected even with a valid token
    let with_origin = client
        .post(format!("{origin}/_local/shutdown"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .header(header::ORIGIN, "http://tauri.localhost")
        .send()
        .await
        .unwrap();
    assert_eq!(with_origin.status(), StatusCode::FORBIDDEN);
    assert!(
        with_origin
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );

    let with_fetch_site = client
        .get(format!("{origin}/_local/status"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(with_fetch_site.status(), StatusCode::FORBIDDEN);

    // Bad Host header -> 403
    let bad_host = client
        .get(format!("{origin}/_local/status"))
        .header(header::HOST, format!("evil.example:{port}"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .send()
        .await
        .unwrap();
    assert_eq!(bad_host.status(), StatusCode::FORBIDDEN);

    // Method not allowed includes Allow header
    let wrong_method = client
        .get(format!("{origin}/_local/shutdown"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_method.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(wrong_method.headers().get(header::ALLOW).unwrap(), "POST");

    // Valid GET /_local/status succeeds with security headers
    let status = client
        .get(format!("{origin}/_local/status"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .send()
        .await
        .unwrap();
    assert_eq!(status.status(), StatusCode::OK);
    assert_eq!(
        status.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert_eq!(
        status
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    assert_eq!(
        status.headers().get(header::X_FRAME_OPTIONS).unwrap(),
        "DENY"
    );
    let body: Value = status.json().await.unwrap();
    assert_eq!(body["status"], "ok");
    assert_eq!(body["instanceId"], control.instance_id());
    assert_eq!(body["servesWeb"], false);
    assert_eq!(body["servesUserscript"], true);

    // Valid POST /_local/shutdown triggers graceful server exit
    let stop = client
        .post(format!("{origin}/_local/shutdown"))
        .header(STOP_TOKEN_HEADER, control.stop_token())
        .send()
        .await
        .unwrap();
    assert_eq!(stop.status(), StatusCode::OK);
    server.await.unwrap();

    // Remote playlist_router must never expose local control routes even if local_control is set
    let remote_db = dir.path().join("remote-control.sqlite3");
    let (remote_control, _rx) = LocalControl::new(false, false);
    let remote_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let remote_port = remote_listener.local_addr().unwrap().port();
    let (remote_tx, remote_rx) = oneshot::channel::<()>();
    let remote_app = playlist_router_with_options(
        remote_identity(),
        SqliteStore::open(&remote_db).unwrap(),
        ServiceRuntimeOptions {
            local_control: Some(remote_control.clone()),
            ..Default::default()
        },
    );
    let remote_server = tokio::spawn(async move {
        axum::serve(remote_listener, remote_app)
            .with_graceful_shutdown(async {
                let _ = remote_rx.await;
            })
            .await
            .unwrap();
    });

    for (method, path) in [
        (reqwest::Method::GET, "/_local/status"),
        (reqwest::Method::POST, "/_local/shutdown"),
    ] {
        let resp = client
            .request(method, format!("http://127.0.0.1:{remote_port}{path}"))
            .header(STOP_TOKEN_HEADER, remote_control.stop_token())
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    let _ = remote_tx.send(());
    remote_server.await.unwrap();
}

#[tokio::test]
async fn single_instance_reuses_upgrades_opens_browser_and_recovers_from_stale_state() {
    let dir = tempdir().unwrap();
    let dist = create_fake_dist(dir.path());
    let script = create_fake_userscript(dir.path());
    let db = dir.path().join("data").join("playlists.sqlite3");
    let state_path = local_runtime_state_path(&db);

    // Seed a stale state file pointing to an unused port; startup must clean it up.
    let stale_probe = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let dead_port = stale_probe.local_addr().unwrap().port();
    drop(stale_probe);
    let stale = LocalRuntimeState {
        pid: 999_999,
        port: dead_port,
        url: format!("http://127.0.0.1:{dead_port}"),
        instance_id: "stale-instance".into(),
        stop_token: "stale-token".into(),
        serves_web: true,
        serves_userscript: true,
        started_at_ms: 1,
    };
    write_runtime_state_atomic(&state_path, &stale).unwrap();

    // 1. Start API-only instance.
    let opened_urls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let api_config = LocalServerConfig {
        port: PortPreference::Explicit(0),
        dist: None,
        userscript: None,
        database: db.clone(),
        open_web: false,
        open_userscript: false,
    };
    let (_ext_tx1, ext_rx1) = oneshot::channel::<()>();
    let opener1 = Arc::clone(&opened_urls);
    let api_cfg_clone = api_config.clone();
    let api_task = tokio::spawn(async move {
        run_local_service_with_opener(
            &api_cfg_clone,
            async {
                let _ = ext_rx1.await;
            },
            move |url| {
                opener1.lock().unwrap().push(url);
                Ok(())
            },
        )
        .await
        .map_err(|err| err.to_string())
    });

    let api_state = wait_for_runtime_state(&state_path, false, false).await;
    assert_ne!(api_state.instance_id, "stale-instance");
    assert_eq!(api_state.pid, std::process::id());

    // 2. Repeated --local-api launch reuses the running instance without duplicating it.
    let opener2 = Arc::clone(&opened_urls);
    let reuse_outcome =
        run_local_service_with_opener(&api_config, std::future::pending(), move |u| {
            opener2.lock().unwrap().push(u);
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        reuse_outcome,
        LocalLaunchOutcome::Reused {
            url: api_state.url.clone(),
            pid: api_state.pid,
        }
    );

    // 3. Launching --local <dist> --userscript <file> --open-web upgrades the running API-only instance.
    let web_config = LocalServerConfig {
        port: PortPreference::Explicit(0),
        dist: Some(dist.clone()),
        userscript: Some(script.clone()),
        database: db.clone(),
        open_web: true,
        open_userscript: false,
    };
    let (_ext_tx2, ext_rx2) = oneshot::channel::<()>();
    let opener3 = Arc::clone(&opened_urls);
    let web_cfg_clone = web_config.clone();
    let web_task = tokio::spawn(async move {
        run_local_service_with_opener(
            &web_cfg_clone,
            async {
                let _ = ext_rx2.await;
            },
            move |url| {
                opener3.lock().unwrap().push(url);
                Ok(())
            },
        )
        .await
        .map_err(|err| err.to_string())
    });

    // Previous API-only task exits cleanly as part of the capability upgrade.
    let api_outcome = api_task.await.unwrap().unwrap();
    assert!(matches!(api_outcome, LocalLaunchOutcome::Started { .. }));

    let web_state = wait_for_runtime_state(&state_path, true, true).await;
    assert_ne!(web_state.instance_id, api_state.instance_id);

    // Wait briefly for the spawned browser opener task to record the Web URL.
    let expected_web_url = format!("{}/", web_state.url);
    let opener_deadline = Instant::now() + Duration::from_secs(2);
    while !opened_urls.lock().unwrap().contains(&expected_web_url) {
        assert!(
            Instant::now() < opener_deadline,
            "opener did not receive web URL"
        );
        sleep(Duration::from_millis(20)).await;
    }

    // 4. Launching --local-api --userscript <file> --open-userscript reuses the upgraded instance
    //    and opens /setup/userscript.
    let userscript_config = LocalServerConfig {
        port: PortPreference::Explicit(0),
        dist: None,
        userscript: Some(script.clone()),
        database: db.clone(),
        open_web: false,
        open_userscript: true,
    };
    let opener4 = Arc::clone(&opened_urls);
    let reuse_userscript =
        run_local_service_with_opener(&userscript_config, std::future::pending(), move |url| {
            opener4.lock().unwrap().push(url);
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(
        reuse_userscript,
        LocalLaunchOutcome::Reused {
            url: web_state.url.clone(),
            pid: web_state.pid,
        }
    );
    assert!(
        opened_urls
            .lock()
            .unwrap()
            .contains(&format!("{}/setup/userscript", web_state.url))
    );

    // 5. stop_local_service stops the running instance cleanly and removes the state file.
    let stopped = stop_local_service(&db).await.unwrap();
    assert_eq!(
        stopped,
        StopOutcome::Stopped {
            url: web_state.url.clone(),
            pid: web_state.pid,
        }
    );
    let web_outcome = web_task.await.unwrap().unwrap();
    assert!(matches!(web_outcome, LocalLaunchOutcome::Started { .. }));
    assert!(!state_path.exists());

    // Calling stop_local_service when nothing is running is idempotent.
    assert_eq!(
        stop_local_service(&db).await.unwrap(),
        StopOutcome::NotRunning
    );
}

#[tokio::test]
async fn binary_cli_supports_local_api_single_instance_reuse_and_stop() {
    let dir = tempdir().unwrap();
    let script = create_fake_userscript(dir.path());
    let db = dir.path().join("bin-data").join("playlists.sqlite3");
    let state_path = local_runtime_state_path(&db);
    let bin = env!("CARGO_BIN_EXE_am-web-service");

    let mut child = Command::new(bin)
        .args(["--local-api", "--userscript", script.to_str().unwrap()])
        .env("AM_WEB_PORT", "0")
        .env("AM_WEB_DATABASE_FILE", &db)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Read the first readiness line so we know the child is listening and state is written.
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    reader.read_line(&mut first_line).unwrap();
    assert!(
        first_line.contains("Any Music local backend is available at http://127.0.0.1:"),
        "unexpected startup output: {first_line}"
    );

    let state = read_runtime_state(&state_path).unwrap().unwrap();
    assert_eq!(state.pid, child.id());
    assert!(!state.serves_web);
    assert!(state.serves_userscript);

    // Verify API health and userscript setup routes are live on the bound URL.
    let client = loopback_client();
    let health = client
        .get(format!("{}/api/v1/health", state.url))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    let setup_js = client
        .get(format!("{}/setup/any-music.user.js", state.url))
        .send()
        .await
        .unwrap();
    assert_eq!(setup_js.status(), StatusCode::OK);
    assert_eq!(setup_js.text().await.unwrap(), SAMPLE_USERSCRIPT);

    // Launching a second --local-api process reuses the running instance and exits 0 immediately.
    let second = Command::new(bin)
        .args(["--local-api"])
        .env("AM_WEB_PORT", "0")
        .env("AM_WEB_DATABASE_FILE", &db)
        .output()
        .unwrap();
    assert!(
        second.status.success(),
        "second launch failed: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let second_stdout = String::from_utf8_lossy(&second.stdout);
    assert!(
        second_stdout.contains(&format!("already running at {}/", state.url)),
        "expected reuse message, got: {second_stdout}"
    );

    // --stop shuts down the first process cleanly and deletes local-runtime.json.
    let stop_out = Command::new(bin)
        .args(["--stop"])
        .env("AM_WEB_DATABASE_FILE", &db)
        .output()
        .unwrap();
    assert!(
        stop_out.status.success(),
        "--stop failed: {}",
        String::from_utf8_lossy(&stop_out.stderr)
    );
    let stop_stdout = String::from_utf8_lossy(&stop_out.stdout);
    assert!(
        stop_stdout.contains(&format!(
            "Stopped Any Music local backend at {}/.",
            state.url
        )),
        "unexpected --stop output: {stop_stdout}"
    );

    let child_status = child.wait().unwrap();
    assert!(child_status.success(), "child did not exit cleanly");
    assert!(!state_path.exists());

    // Second --stop is idempotent and exits 0.
    let second_stop = Command::new(bin)
        .args(["--stop"])
        .env("AM_WEB_DATABASE_FILE", &db)
        .output()
        .unwrap();
    assert!(second_stop.status.success());
    assert!(
        String::from_utf8_lossy(&second_stop.stdout).contains("is not running"),
        "expected not running output"
    );
}

#[tokio::test]
async fn concurrent_local_launches_serialize_via_startup_lock_and_reuse_single_instance() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("race-data").join("playlists.sqlite3");
    let config = LocalServerConfig {
        port: PortPreference::Explicit(0),
        dist: None,
        userscript: None,
        database: db.clone(),
        open_web: false,
        open_userscript: false,
    };

    let cfg_a = config.clone();
    let cfg_b = config.clone();
    let mut task_a = tokio::spawn(async move {
        run_local_service_with_opener(&cfg_a, std::future::pending(), |_| Ok(()))
            .await
            .map_err(|err| err.to_string())
    });
    let mut task_b = tokio::spawn(async move {
        run_local_service_with_opener(&cfg_b, std::future::pending(), |_| Ok(()))
            .await
            .map_err(|err| err.to_string())
    });

    // Exactly one of the two concurrent launches should return Reused quickly while the other serves.
    let (reused_result, server_task) = tokio::select! {
        res = &mut task_a => (res.unwrap().unwrap(), task_b),
        res = &mut task_b => (res.unwrap().unwrap(), task_a),
    };
    let reused_url = match reused_result {
        LocalLaunchOutcome::Reused { url, .. } => url,
        other => panic!("expected one concurrent launch to reuse, got {other:?}"),
    };

    let stop_outcome = stop_local_service(&db).await.unwrap();
    assert_eq!(
        stop_outcome,
        StopOutcome::Stopped {
            url: reused_url.clone(),
            pid: std::process::id(),
        }
    );

    let started_result = server_task.await.unwrap().unwrap();
    assert_eq!(
        started_result,
        LocalLaunchOutcome::Started {
            url: reused_url,
            pid: std::process::id(),
        }
    );
}
