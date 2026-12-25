# Web backend

Read the [Web module](../../docs/en/modules/web.md) and [user ownership inventory](../../docs/en/modules/web-host-ownership.md).

- Keep the executable in the root Cargo workspace and Web frontend composition in `apps/web`. The backend has no dependency on Tauri, plugin authority crates, or OS keyring (`scripts/check-rust-workspace.mjs`).
- Preserve the one-way layered layout (`http -> service -> domain`, `repository -> domain`, plus `config`, `auth`, and `source_gateway`). Keep `service/` independent of `rusqlite` so persistence stays portable behind repository traits.
- Maintain SQLite WAL concurrency (read-only pool + single serialized writer with `BEGIN IMMEDIATE`, `foreign_keys = ON`, `busy_timeout = 5s`, exclusive `<db>.lock` process lock, and graceful shutdown `PRAGMA wal_checkpoint(TRUNCATE)`). Evolve schema only through forward migrations (`schema_migrations` + `user_version`, currently v3) and keep offline `--preflight` compatible with v1–v3.
- Authenticate every protected route into an `Actor` before dispatching operations. Enforce granular permissions (`playlists:read`, `playlists:create`, `playlists:write`, `library:read`, `library:write`), `owner_id` isolation, DB-level uniqueness and composite foreign keys, bounded request bodies, `Cache-Control: no-store`, route-accurate `Allow` headers on `405`, and structured `AppErrorState` errors.
- Validate uploaded covers by both declared `Content-Type` and magic bytes (JPEG/PNG/WebP), enforce per-cover and per-owner budgets, and protect playlist-referenced covers from deletion. Keep `/api/v1/sources*` strictly read-only with bounded concurrency/timeouts and an empty default registry.
- The explicit `--local <web-dist>` launcher listens only on `127.0.0.1`, redirects `/` to `/index.html` (keeping `/local-playlists.html` and `/remote.html` as compatibility redirects), validates `Host` and `Sec-Fetch-Site: same-origin`, and keeps SQLite outside `dist`.
- Run `cargo test -p am-web-service --locked`, `pnpm build:web-service`, and `pnpm check:web:deployment` from the root. Loopback tests use synthetic identities; live browser or provider inspection requires an explicit request.
