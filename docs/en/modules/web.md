---
documentType: module-contract
runtimeScope: repository
---

# Web workbench & unified Rust backend

[中文](../../zh-cn/板块/Web工作台.md)

`apps/web` mounts the shared embedded workbench with the complete Classic theme (`@any-music/music-workbench`, `@any-music/ui`, `@any-music/theme-default`, `@any-music/plugin-tag-management`) from a single main entry (`index.html`) backed by `@any-music/service-client` and the standalone Rust service (`crates/am-web-service`).

At startup, `bootstrapWebWorkbench` probes `GET ./api/v1/health` (or the configured server URL) through `BackendSessionStore`:

- **Local service (`am-web-service --local`)**: hydrates the authoritative library, playlists, tags, history, covers, and Bilibili / NetEase source accounts from SQLite before mount and commits changes through `ServerStorageBridge` and `ServerPlaylistCoverCache`.
- **Remote HTTPS service**: authenticates with an externally issued RS256 Bearer JWT. Keeps the token and hydrated mirror in memory, hydrates the server-authoritative library and accounts after connecting, and clears state while aborting in-flight requests on disconnect.
- **Offline fallback**: when no backend is connected yet, Classic still renders with empty in-memory storage and prompts the user to connect under **Settings → 服务端连接**.

The backend database is the single source of truth—no bidirectional `localStorage` sync is used. When browser storage contains legacy `any-music:web:local-library:v1` data, the connection panel offers an explicit one-time import into the active server library (`POST /api/v1/library/import`).

Web exposes desktop-parity platform selection (**哔哩哔哩** and **网易云音乐**), multi-account QR login, and account switching via `@any-music/service-client` (`createBackendMusicSources`, `BackendAccountRuntime`, `BackendAccountSettingsPanel`, `BackendAccountSettingsOverlay`, `BackendAccountSwitchDialog`). Web fixes `externalPlugins: none` and keeps media bytes, cookies, and ephemeral URLs out of product snapshots.

Run `pnpm build:web` and serve `apps/web/dist` from one HTTP(S) origin, including its `assets` directory. Relative build URLs allow a subpath deployment. See the [unified Rust backend acceptance record](../changes/acceptance/2026/12/unified-rust-backend.md) and earlier [Web full-stack acceptance record](../changes/acceptance/2026/12/web-fullstack-architecture.md).

## Run locally with SQLite

1. From the repository root, run `pnpm build:web` and `pnpm start:web:local`.
2. Open the printed URL (default `http://127.0.0.1:8787/`) in your browser. If `8787` is already occupied and `AM_WEB_PORT` is unset, `am-web-service` automatically shifts sequentially through `8787..=8806` (falling back to an OS-assigned ephemeral port if the entire window is busy) and aligns `Host` validation with the bound port. `/` redirects directly to `/index.html`, mounting the full Classic workbench backed by local SQLite. Userscript (`apps/userscript`) and Desktop (`apps/tauri`) default to `http://127.0.0.1:8787` and automatically discover a shifted `local-service` within `8787..=8806` when `8787` is unavailable, so all three clients share the same library, playlists, tags, covers, and Bilibili / NetEase accounts.
3. Press `Ctrl+C` in the launch terminal to stop cleanly (which closes readers and runs `PRAGMA wal_checkpoint(TRUNCATE)`). Start it again with the same database file to reopen the library.

The local service listens only on `127.0.0.1`, validates the `Host` header (`127.0.0.1:<port>` or `localhost:<port>`), and accepts:

- Same-origin browser requests (`Sec-Fetch-Site: same-origin`)
- Userscript `GM_xmlhttpRequest` requests carrying `X-Any-Music-Client: userscript` (without cross-site browser `Origin`)
- Tauri desktop requests carrying `X-Any-Music-Client: tauri` (with loopback `tauri.localhost` CORS)

Local requests map to the single `web-local` installation owner with full local permissions (`playlists:read`, `playlists:create`, `playlists:write`, `library:read`, `library:write`). By default, `any-music/web/playlists.sqlite3` and the local ChaCha20-Poly1305 credential key (`credential.key`) live in the OS user data directory (`%LOCALAPPDATA%` on Windows) alongside an exclusive `<db>.lock` process lock. Set `AM_WEB_DATABASE_FILE` to use another persistent file outside `apps/web/dist`, `AM_WEB_CREDENTIAL_KEY_FILE` for an explicit master key file, or `AM_WEB_PORT` to change the port. [Read-only ownership preflight](web-host-ownership.md#read-only-migration-preflight).

## Standalone Rust backend (`crates/am-web-service`)

`crates/am-web-service` is the independently deployable Rust backend in the root Cargo workspace shared by Web, Userscript, and Tauri. It runs on multi-threaded Tokio with Axum and SQLite WAL (4 read-only pool connections + single serialized writer with `BEGIN IMMEDIATE`, `foreign_keys = ON`, `busy_timeout = 5s`, exclusive `<db>.lock` process lock, and graceful shutdown WAL checkpoint). The codebase separates `config`, `auth`, `crypto`, `domain`, `repository`, `service`, and `http`.

Versioned forward migrations (`schema_migrations` + `user_version = 4`, preserving `PRAGMA application_id = 0x414d5750`) losslessly upgrade v1 → v2 → v3 → v4 databases:

- **Health**: `GET /api/v1/health` returns `{ status, mode, schemaVersion }` without leaking private data.
- **Library & namespaces**: `GET /api/v1/library` (full snapshot with `ETag`/`If-None-Match`), `PUT/DELETE /api/v1/library/tracks/{track_id}` (tracks, favorites and published custom recipes), `POST /api/v1/library/import` (one-time local import, up to 8 MiB), `PUT /api/v1/library/history/{track_id}`, `DELETE /api/v1/library/history`, `PATCH /api/v1/library/settings`, and `GET /api/v1/namespaces/{namespace}` + `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}` (including `workbench` settings and tag namespaces).
- **Playlists**: `GET/POST /api/v1/playlists`, `PUT /api/v1/playlists/order`, `GET/PATCH/DELETE /api/v1/playlists/{id}`, and `PUT /api/v1/playlists/{id}/tracks` with DB-enforced `UNIQUE(owner_id, name_normalized)`, composite tenant foreign keys, optimistic concurrency (`expectedRevision` / `If-Match`), 4 KiB metadata body limit, and 1,000 playlists per owner.
- **Controlled covers**: `POST /api/v1/covers`, `GET/DELETE /api/v1/covers/{cover_id}` (with `ETag`/`If-None-Match`), and `POST /api/v1/covers/retain`. Uploads validate both declared `Content-Type` and magic bytes (JPEG/PNG/WebP), enforce 512 KiB/cover, 200 covers/owner, and 8 MiB/owner budgets, keep covers strictly owner-scoped, and reject deleting covers still referenced by a playlist.
- **Source accounts, QR login & encrypted CookieStore (Schema v4)**: `GET/POST /api/v1/accounts`, `PATCH/DELETE /api/v1/accounts/{account_id}`, `POST /api/v1/accounts/{account_id}/check`, `POST /api/v1/accounts/{account_id}/qr/{start,poll,cancel}`, and `POST /api/v1/accounts/{account_id}/http`. Supports `bilibili` and `netease` pure-HTTP QR login; persists each account's `reqwest_cookie_store::CookieStore` JSON encrypted with ChaCha20-Poly1305 in `source_account_credentials` (strictly isolated per `owner_id`), enforces host allowlists, rejects caller-supplied credential headers, and persists refreshed cookies after upstream requests.
- **Opaque Range media stream grants**: `POST /api/v1/media/grants`, `DELETE /api/v1/media/grants/{grant_id}`, and `GET /api/v1/media/{grant_id}`. Issues short-lived opaque playback grants for allowlisted Bilibili / NetEase media hosts, forwards account cookies and required `Referer`, supports `Range` / `206 Partial Content`, and immediately revokes active grants when an account is disabled or deleted.

In remote mode, the configured issuer supplies short-lived RS256 access JWTs with `typ: at+jwt`, `iss`, `aud`, `sub`, `iat` and `exp`. The service checks the pinned public key, exact issuer, dedicated audience, expiry and a ten-minute maximum token age. Subject bindings map verified subjects to a service-local user ID and granular permissions: `playlists:read`, `playlists:create`, `playlists:write`, `library:read`, and `library:write`. A missing or invalid token returns `401`; an unbound subject or missing permission returns `403`. All API responses set `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, route-accurate `Allow` headers on `405`, and structured `AppErrorState` errors. [JWT verification options](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html).

### Future HTTPS deployment

1. Run `pnpm build:web-service` to build the Rust executable. Deploy `target/release/am-web-service` (`am-web-service.exe` on Windows) for the server's operating system and architecture, then start it with the environment below. Keep the SQLite database, lock file, credential key file, and binding file in a private service directory outside the document root.
2. Deploy the `pnpm build:web` output as static files on an HTTPS origin. On that origin, forward `api/v1/*` under the same static prefix to upstream `/api/v1/*` (for example, `/music/api/v1/*` → `/api/v1/*`). Preserve the HTTP method, `Authorization`, `Content-Type`, `Range`, `If-None-Match`, `If-Match` headers and request body. Keep authorization headers and request bodies out of proxy logs.
3. For cross-origin desktop or browser clients, configure `AM_WEB_CORS_ORIGINS` as a comma-separated allowlist of origins. Userscript clients reach cloud HTTPS endpoints directly via `GM_xmlhttpRequest` (configure the backend URL and Bearer token in **Settings → 服务端连接**).
4. Provision bindings before startup. Keep a single service instance per SQLite database file (`<db>.lock` rejects accidental multi-process writers).

Before deploying, build both artifacts and run `pnpm check:web:deployment` from the repository root with OpenSSL on `PATH`. This check starts the release executable behind a temporary loopback HTTPS origin under `/music/` using generated identities and a temporary SQLite database, verifying static assets, `/api/v1/health` (`schemaVersion: 4`), library/playlist/cover/namespace/account APIs, cross-owner isolation, permission checks, downtime `502`, and restart recovery. [Smoke check results](../changes/acceptance/2026/12/web-https-smoke.md).

| Environment variable          | Value                                                                                                                                                                                                                                                       |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | Exact HTTPS issuer, for example `https://identity.example.test`                                                                                                                                                                                             |
| `AM_WEB_AUTH_AUDIENCE`        | Dedicated audience, for example `any-music-web`                                                                                                                                                                                                             |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | Identity provider's RSA public key as SPKI PEM                                                                                                                                                                                                              |
| `AM_WEB_BINDINGS_FILE`        | JSON array of entries such as `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create","playlists:write","library:read","library:write"]}`                          |
| `AM_WEB_DATABASE_FILE`        | File in the service-owned persistent directory                                                                                                                                                                                                              |
| `AM_WEB_CREDENTIAL_KEY_FILE`  | Optional path to 32-byte ChaCha20-Poly1305 master key file (defaults to `<db_dir>/credential.key`)                                                                                                                                                          |
| `AM_WEB_CORS_ORIGINS`         | Optional comma-separated CORS origin allowlist for cross-origin clients (e.g. Tauri desktop)                                                                                                                                                                |
| `AM_WEB_BIND`, `AM_WEB_PORT`  | Listener address and port, default `127.0.0.1:8787` (when `AM_WEB_PORT` is unset, retries `8787..=8806` on port conflict then falls back to an OS-assigned port; set `AM_WEB_PORT=0` for an immediate OS-assigned port or a non-zero port to bind strictly) |

Full Classic workbench sessions require `library:read` (and `library:write` for mutations and account management). Legacy or narrow API clients can still be scoped to `playlists:read`, `playlists:create`, or `playlists:write`. Provider sign-in and account provisioning remain operator-managed. See [unified Rust backend acceptance](../changes/acceptance/2026/12/unified-rust-backend.md) and [Web full-stack acceptance](../changes/acceptance/2026/12/web-fullstack-architecture.md).
