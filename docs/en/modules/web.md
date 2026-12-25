---
documentType: module-contract
runtimeScope: repository
---

# Web workbench

[中文](../../zh-cn/板块/Web工作台.md)

`apps/web` mounts the shared embedded workbench with the complete Classic theme (`@any-music/music-workbench`, `@any-music/ui`, `@any-music/theme-default`) from a single main entry (`index.html`). At startup, `bootstrapWebWorkbench` probes `GET ./api/v1/health` to select one of three runtime modes:

- `standalone`: static hosting with no backend service. Persists stable workbench values under `any-music:web:` in browser `localStorage` and stores playlist covers in browser-local memory cache.
- `local-service`: loopback `am-web-service --local`. Hydrates the authoritative library and `workbench` namespaces from SQLite before mount and commits changes through `ServerStorageBridge` and server-backed `PlaylistCoverCache`.
- `remote-service`: hosted HTTPS deployment with externally issued RS256 Bearer JWTs. Starts with in-memory session controls (`WebSessionStore`, auto-opened via `?connect=remote`), hydrates the server-authoritative library after connecting, and clears state while aborting in-flight requests on disconnect.

In both `local-service` and `remote-service`, the backend database is the single source of truth—no bidirectional `localStorage` sync is used. When browser storage contains legacy `any-music:web:local-library:v1` data, the connection panel offers an explicit one-time import into the active server library (`POST /api/v1/library/import`). Legacy bookmarks to `remote.html` and `--local`'s `/local-playlists.html` render a lightweight compatibility redirect into `./index.html` (`./index.html?connect=remote` for remote; append `?stay=1` to pause auto-redirect).

It ships two distinct two-second synthetic WAV tracks (`test-track.wav`, `test-high-tone.wav`). In Classic, open **发现**, search for **同源测试**, and choose **查看歌曲** to play the results. Create a playlist in **我的歌单**, add tracks from each track’s **操作** menu, edit metadata or covers under **歌单信息**, reorder tracks, compose custom `audio-composition` recipes, or remove selected tracks through **操作器**. In `standalone` mode, a `localStorage` quota failure surfaces `storage-write-failed` (`AM-5002`) through Classic while retaining the in-page edit for retry.

The built-in test source resolves each stable track identity to its bundled same-origin URL on demand. The shared audio element tries native playback first; the fallback HTTP port permits GET for those exact assets with bounded byte reads, cancellation and redirect rejection. Custom track recipes store only stable source recipes, compile segments on demand, and support cancellation and export. Web fixes `externalPlugins: none` and reserves a bounded read-only server source gateway (`/api/v1/sources*`, empty registry by default).

Run `pnpm build:web` and serve `apps/web/dist` from one HTTP(S) origin, including its `assets` directory. Relative build URLs allow a subpath deployment. See the [Web full-stack acceptance record](../changes/acceptance/2026/12/web-fullstack-architecture.md) and earlier [workbench verification](../changes/acceptance/2026/12/web-first-workbench-flow.md).

## Run locally with SQLite

1. From the repository root, run `pnpm build:web` and `pnpm start:web:local`.
2. Open `http://127.0.0.1:8787/` in your browser. `/` redirects directly to `/index.html`, mounting the full Classic workbench backed by local SQLite. Reload or restart the service to verify full library, playlist, cover, history and custom recipe persistence. Legacy `/local-playlists.html` redirects into `/index.html`.
3. Press `Ctrl+C` in the launch terminal to stop cleanly (which closes readers and runs `PRAGMA wal_checkpoint(TRUNCATE)`). Start it again with the same database file to reopen the library.

The local service listens only on `127.0.0.1`, checks the exact `Host` header, and accepts same-origin (`Sec-Fetch-Site: same-origin`) API requests for the single `web-local` installation owner with full local permissions (`playlists:read`, `playlists:create`, `playlists:write`, `library:read`, `library:write`) and no provider account. By default, `any-music/web/playlists.sqlite3` lives in the OS user data directory (`%LOCALAPPDATA%` on Windows) alongside an exclusive `<db>.lock` process lock. Set `AM_WEB_DATABASE_FILE` to use another persistent file outside `apps/web/dist`, or `AM_WEB_PORT` to change the port. [Read-only ownership preflight](web-host-ownership.md#read-only-migration-preflight).

After building both outputs, you can also run the platform binary directly with `--local apps/web/dist`. The build guide below describes the separate bearer-authenticated deployment mode.

## Private remote playlists

`crates/am-web-service` is the Web platform's independently deployable Rust backend in the root Cargo workspace. It runs on multi-threaded Tokio with Axum and SQLite WAL (4 read-only pool connections + single serialized writer with `BEGIN IMMEDIATE`, `foreign_keys = ON`, `busy_timeout = 5s`, exclusive `<db>.lock` process lock, and graceful shutdown WAL checkpoint). The codebase separates `config`, `auth`, `domain`, `repository`, `service`, `http`, and `source_gateway` so persistence remains isolated behind repository traits.

Versioned forward migrations (`schema_migrations` + `user_version = 3`, preserving `PRAGMA application_id = 0x414d5750`) losslessly upgrade v1 → v2 → v3 databases:

- **Health**: `GET /api/v1/health` returns `{ status, mode, schemaVersion }` without leaking private data.
- **Library & namespaces**: `GET /api/v1/library` (full snapshot with `ETag`/`If-None-Match`), `PUT/DELETE /api/v1/library/tracks/{track_id}` (tracks, favorites and published custom recipes), `POST /api/v1/library/import` (one-time local import, up to 8 MiB), `PUT /api/v1/library/history/{track_id}`, `DELETE /api/v1/library/history`, `PATCH /api/v1/library/settings`, and `GET /api/v1/namespaces/{namespace}` + `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}`.
- **Playlists**: `GET/POST /api/v1/playlists`, `PUT /api/v1/playlists/order`, `GET/PATCH/DELETE /api/v1/playlists/{id}`, and `PUT /api/v1/playlists/{id}/tracks` with DB-enforced `UNIQUE(owner_id, name_normalized)`, composite tenant foreign keys, optimistic concurrency (`expectedRevision` / `If-Match`), 4 KiB metadata body limit, and 1,000 playlists per owner.
- **Controlled covers**: `POST /api/v1/covers`, `GET/DELETE /api/v1/covers/{cover_id}` (with `ETag`/`If-None-Match`), and `POST /api/v1/covers/retain`. Uploads validate both declared `Content-Type` and magic bytes (JPEG/PNG/WebP), enforce 512 KiB/cover, 200 covers/owner, and 8 MiB/owner budgets, keep covers strictly owner-scoped, and reject deleting covers still referenced by a playlist.
- **Bounded read-only source gateway**: `GET /api/v1/sources`, `POST /api/v1/sources/{source_id}/search`, and `POST /api/v1/sources/{source_id}/resolve` expose a read-only server source port (`SourceGatewayRegistry::empty()` by default) with per-source concurrency and timeout budgets.

The configured issuer supplies short-lived RS256 access JWTs with `typ: at+jwt`, `iss`, `aud`, `sub`, `iat` and `exp`. The service checks the pinned public key, exact issuer, dedicated audience, expiry and a ten-minute maximum token age. Subject bindings map verified subjects to a service-local user ID and granular permissions: `playlists:read`, `playlists:create`, `playlists:write`, `library:read`, and `library:write` (where `library:read` implies playlist read and `library:write` implies playlist create/write). A missing or invalid token returns `401`; an unbound subject or missing permission returns `403`. All API responses set `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`, route-accurate `Allow` headers on `405`, and structured `AppErrorState` errors. [JWT verification options](https://docs.rs/jsonwebtoken/12.0.0/jsonwebtoken/struct.Validation.html).

In `remote-service` mode, open `index.html` (or `?connect=remote`) and supply an access token issued for this service. The app keeps the token and hydrated mirror in memory, commits edits serially, and clears state while cancelling pending requests on disconnect. [User and resource ownership](web-host-ownership.md).

### Future HTTPS deployment

1. Run `pnpm build:web-service` to build the Rust executable. Deploy `target/release/am-web-service` (`am-web-service.exe` on Windows) for the server's operating system and architecture, then start it with the environment below. Keep the SQLite database, lock file and binding file in a private service directory outside the document root.
2. Deploy the `pnpm build:web` output as static files on an HTTPS origin. On that origin, forward `api/v1/*` under the same static prefix to upstream `/api/v1/*` (for example, `/music/api/v1/*` → `/api/v1/*`). Preserve the HTTP method, `Authorization`, `Content-Type`, `If-None-Match`, `If-Match` headers and request body. Keep authorization headers and request bodies out of proxy logs. Use a loopback address for direct local testing.
3. Provision bindings before startup. Multiple verified subjects may share an owner only when the operator gives them the same local user ID. To revoke a binding or rotate the verification key, update the configuration and restart the service. Keep a single service instance per SQLite database file (`<db>.lock` rejects accidental multi-process writers).

Before deploying, build both artifacts and run `pnpm check:web:deployment` from the repository root with OpenSSL on `PATH`. This check starts the release executable behind a temporary loopback HTTPS origin under `/music/` using generated identities and a temporary SQLite database, verifying static assets, `/api/v1/health`, full v2/v3 library/playlist/cover/namespace/source APIs, cross-owner isolation, permission checks, downtime `502` + static WAV fallback, and restart recovery. [Smoke check results](../changes/acceptance/2026/12/web-https-smoke.md).

| Environment variable          | Value                                                                                                                                                                                                                              |
| ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AM_WEB_AUTH_ISSUER`          | Exact HTTPS issuer, for example `https://identity.example.test`                                                                                                                                                                    |
| `AM_WEB_AUTH_AUDIENCE`        | Dedicated audience, for example `any-music-web`                                                                                                                                                                                    |
| `AM_WEB_AUTH_PUBLIC_KEY_FILE` | Identity provider's RSA public key as SPKI PEM                                                                                                                                                                                     |
| `AM_WEB_BINDINGS_FILE`        | JSON array of entries such as `{"subject":"example-subject","localUserId":"local-user:aaaaaaaa-bbbb-4ccc-addd-eeeeeeeeeeee","permissions":["playlists:read","playlists:create","playlists:write","library:read","library:write"]}` |
| `AM_WEB_DATABASE_FILE`        | File in the service-owned persistent directory                                                                                                                                                                                     |
| `AM_WEB_BIND`, `AM_WEB_PORT`  | Listener address and port, default `127.0.0.1:8787`                                                                                                                                                                                |

Full Classic workbench sessions require `library:read` (and `library:write` for mutations). Legacy or narrow API clients can still be scoped to `playlists:read`, `playlists:create`, or `playlists:write`. Provider sign-in and account provisioning remain operator-managed. See the [Web full-stack acceptance record](../changes/acceptance/2026/12/web-fullstack-architecture.md) and [remote playlist acceptance record](../changes/acceptance/2026/12/web-host-playlists.md).
