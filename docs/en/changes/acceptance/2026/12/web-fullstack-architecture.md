---
documentType: change-acceptance
runtimeScope: repository
status: passed
---

# Web full-stack architecture split and unified Classic workbench

[中文](../../../../../zh-cn/变更/验收/2026/12/Web端前后端架构拆分.md)

Consolidate `apps/web` into a single server-authoritative Classic workbench (`index.html`), refactor `crates/am-web-service` into a layered Rust HTTP service backed by SQLite WAL and versioned forward migrations (Schema v3), and apply low-risk Rust workspace hygiene across Tauri storage and package boundary checks.

## Implemented changes

- **Stage 0 — Boundary guards and Rust storage hygiene**: added `apps/web` to `scripts/check-package-boundaries.mjs`; replaced hardcoded `Allow: GET, POST` in `crates/am-web-service/src/error.rs` with per-route `Allow` methods; converted Tauri `load_product_data` / `save_product_data` in `apps/tauri/src-tauri/src/storage/product.rs` to `async` + `spawn_blocking` with locks moved into `RuntimeState` and unified lock-poison error helpers.
- **Stage 1 — Layered backend, SQLite WAL pool, and migration engine**: split `crates/am-web-service` into `config`, `auth`, `domain`, `repository`, `service`, and `http` on multi-threaded Tokio; implemented 4-reader WAL pool + single serialized writer (`BEGIN IMMEDIATE`, `foreign_keys = ON`, `busy_timeout = 5s`, exclusive `<db>.lock`, graceful shutdown `PRAGMA wal_checkpoint(TRUNCATE)`), `schema_migrations` forward runner, lossless v1 → v2 upgrade, `GET /api/v1/health`, and v1/v2 offline `--preflight`.
- **Stage 2 — Complete library REST API and permission matrix**: extended `Permission` (`playlists:read`, `playlists:create`, `playlists:write`, `library:read`, `library:write`) with full local installation access in `--local`; added `/api/v1/library`, `/api/v1/library/tracks/{track_id}`, `/api/v1/library/import`, `/api/v1/library/history*`, `/api/v1/library/settings`, `/api/v1/playlists*` (order/update/delete/tracks), and `/api/v1/namespaces/{namespace}*` with `owner_id` composite foreign keys, `ETag`/`If-None-Match`, optimistic revisions, and bounded JSON bodies.
- **Stage 3 — Unified Classic workbench and server storage bridge**: reorganized `apps/web/src/` into `app/`, `api/`, `platform/`, and `features/`; added `/api/v1/health` runtime-mode detection (`standalone`, `local-service`, `remote-service`), `ServerStorageBridge`, in-memory `WebSessionStore` with one-time explicit local import, and `--local` root `/` redirect to `/index.html` while keeping `remote.html` and `/local-playlists.html` as lightweight compatibility redirects.
- **Stage 4 — Playback, controlled cover storage, and bounded read-only source gateway**: added Schema v3 `playlist_covers` table and v1/v2 → v3 migrations (plus v1–v3 `--preflight`); implemented magic-byte-validated, owner-scoped `/api/v1/covers*` endpoints (512 KiB/cover, 200 covers & 8 MiB/owner, playlist-reference deletion guard) and bounded read-only `/api/v1/sources*` contract defaulting to an empty registry; wired `PlaylistCoverCache` and `server-source-gateway.ts` into `WebSessionStore` and `configureWebWorkbench`.
- **Stage 5 — Deployment smoke check and canonical docs**: upgraded `apps/web/scripts/check-https-deployment.mjs` to proxy `/music/api/v1/*` and verify `/api/v1/health`, full v2/v3 library/playlist/cover/namespace/source endpoints, cross-owner isolation, permission boundaries, expired-token `401`, downtime `502` + static WAV fallback, and restart recovery; updated [Web module](../../../../modules/web.md), [Local user and Web host data ownership](../../../../modules/web-host-ownership.md), and local `AGENTS.md` guides.

## Verification status

- [x] **Targeted automated suites**: `pnpm --filter @any-music/web test` (11 files, 41 tests), `cargo test -p am-web-service --locked` (22 integration tests), and `cargo test --workspace --locked` (including 204 tests in `any-music-tauri`).
- [x] **HTTPS deployment smoke check**: `pnpm build:web`, `pnpm build:web-service`, and `pnpm check:web:deployment` (OpenSSL 3.5.7 on `PATH`, passed on temporary loopback HTTPS `/music/` subpath).
- [x] **Full repository quality gates**: `pnpm check:privacy`, `pnpm check:privacy:history`, `pnpm lint`, `pnpm format:check`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `pnpm check:native`, `pnpm check:rust:boundaries`, `pnpm check:rust:msrv` (Rust 1.90.0), and `pnpm check:rust:deny`.
- [x] **Live browser verification (2026-12-25, Windows x64, zero console errors)**:
  - **Local SQLite (`am-web-service --local apps/web/dist` on `http://127.0.0.1:8787/`)**: `/` redirected to `/index.html` and mounted Classic in `本机 SQLite 服务模式`; discovered `同源测试` and played/switched/seeked both bundled WAV tracks (`206 Partial Content`); created a playlist with an uploaded synthetic PNG cover (`POST /api/v1/covers` `201`, crop dialog confirmed, cover visibly rendered) and added both tracks; `/local-playlists.html` redirected cleanly back to `/index.html`.
  - **Standalone fallback, process restart recovery, and one-time import**: switching the same origin to static-only (`404` on `/api/v1/health`) entered `纯静态浏览器模式` and created a browser `localStorage` playlist; restarting `am-web-service --local` against the same SQLite database restored the SQLite playlist, 2 tracks, uploaded cover (`GET /api/v1/covers/{id}` `200`), and 2 playback history entries; clicking `导入到当前服务端资料库` (`POST /api/v1/library/import` `200`) imported the standalone playlist so both playlists appeared together.
  - **Remote Bearer subpath flow (loopback reverse proxy + Bearer `am-web-service` under `/music/`)**: `/music/remote.html` redirected to `/music/index.html?connect=remote` and opened `服务端连接` in `远程自托管服务模式`; connecting with a synthetic RS256 Bearer token hydrated the remote library, created a remote playlist (`POST /music/api/v1/playlists` `201`), immediately cleared Classic state on `断开连接`, and restored the remote playlist on reconnect.

Public production TLS and real operator identity-provider renewal remain tracked separately in [future deployed-origin browser checks](../../../../plans/future/web-deployed-https-acceptance.md).
