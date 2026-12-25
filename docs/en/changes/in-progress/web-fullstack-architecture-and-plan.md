---
documentType: change-steps
runtimeScope: repository
status: in-progress
---

# Web Full-Stack Architecture and Implementation Plan

[中文](../../../zh-cn/变更/修改中/Web端前后端架构与实现方案.md)

On `feature/web-fullstack`, evolve the Web platform (`apps/web` + `crates/am-web-service`) from a split setup (static `localStorage` Classic demo + standalone minimal remote playlist page) into a unified Classic workbench backed by a layered Rust HTTP service and a migration-ready relational database, while applying low-risk, high-value backend cleanups across the root Rust workspace (including Tauri storage/state hygiene).

## Stage Overview

- [x] **Stage 0**: Low-risk existing-code hygiene and boundary guards (include `apps/web` in boundary checks, remove hardcoded `Allow` header, async Tauri product storage and lock hygiene)
- [x] **Stage 1**: `am-web-service` layered refactor, SQLite WAL read/write concurrency model, and Schema v2 migration runner
- [x] **Stage 2**: Complete library REST API (playlist CRUD/order, tracks/favorites, playback history, custom recipes, scoped namespaces)
- [x] **Stage 3**: `apps/web` structure consolidation and unified Classic workbench server-authoritative integration (plus one-time local import)
- [x] **Stage 4**: Web media playback, controlled cover storage, and bounded source-gateway extension contract
- [ ] **Stage 5**: End-to-end deployment smoke verification, module docs sync, and full repository quality gates

**Current status**: Stage 4 completed (added Schema v3 `playlist_covers` table and forward v1→v2→v3 / v2→v3 migrations with preflight v1–v3 support in `crates/am-web-service`; implemented magic-byte-validated, owner-scoped cover REST endpoints `POST /api/v1/covers`, `GET/DELETE /api/v1/covers/{cover_id}`, and `POST /api/v1/covers/retain` with 512 KiB/cover and 8 MiB/owner budgets plus playlist-reference protection; added bounded read-only server source gateway contract `source_gateway.rs` and `/api/v1/sources*` endpoints defaulting to an empty registry; extended `apps/web/src/api/client.ts` with bounded binary upload/download and added `api/covers.ts`, `api/sources.ts`, server + standalone `PlaylistCoverCache` in `platform/playlist-cover-cache.ts`, and `features/music-sources/server-source-gateway.ts` wired into `WebSessionStore` and `configureWebWorkbench`; verified same-origin playback/seek/switch, server-stored custom recipe recompilation & export/cancel, server cover persistence/reload, and read-only source gateway budgets with automated Rust and Vitest suites).

**Next**: Execute Stage 5 (update `apps/web/scripts/check-https-deployment.mjs`, sync bilingual module docs & local `AGENTS.md`, run full root quality gates, and move the record to `acceptance/`).

---

## 1. Pragmatic Delivery Principles and Stop-Loss Boundaries

To prevent endless back-and-forth loops on high-friction edge features that block acceptance:

1. **Working end-to-end and bug-free first**: Every stage must compile cleanly, pass targeted and regression tests, and leave the repository in an independently verifiable state.
2. **Full Classic workbench reuse**: Reuse `@any-music/music-workbench`, `@any-music/ui`, and `@any-music/theme-default`. `apps/web` only injects runtime ports and lightweight Web host controls rather than building a second UI.
3. **Single authoritative store (Server-Authoritative)**: When connected to the backend, the server database is the single source of truth. Avoid long-lived bidirectional `localStorage` ↔ server sync; provide explicit one-time local import instead.
4. **Stop-loss rule**: If a fine-grained interaction regresses across 2 consecutive fix cycles, fall back to a simpler atomic contract (for example, atomic whole-playlist track-list replacement instead of intricate concurrent reorder patches) so delivery stays bug-free.

### In-Scope vs Deferred Guardrails

| Area                    | In scope (deliver cleanly first)                                                                                    | Deferred / do not loop on                                                                                    |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Music sources & plugins | Built-in same-origin test source + bounded read-only server source port reservation; keep `externalPlugins: 'none'` | Browser QuickJS/WASM external plugin sandbox, anti-bot signing or server-hosted third-party CDP/cookie farms |
| Auth & identity         | Keep `--local` loopback owner + externally issued RS256 Bearer JWT verification + granular permissions              | Self-built registration, password reset, email/MFA, or multi-provider OAuth login UI (kept in external IdPs) |
| Consistency             | Server-authoritative writes + optimistic `revision` checks + one-time local import                                  | Real-time offline multi-device CRDT/cursor bidirectional sync                                                |
| Deployment              | Single `am-web-service` binary + static `apps/web/dist` + SQLite WAL (PostgreSQL-portable repository boundary)      | Redis, message queues, distributed multi-node sessions, or external object-storage orchestration             |
| Shared Rust backend     | Low-risk, non-breaking storage/state/lock improvements                                                              | Refactoring already-accepted `douyin_browser` CDP drivers or `plugins/executor`                              |

---

## 2. Current Architecture Audit (Web + Overall Rust Backend)

### 2.1 Web Frontend (`apps/web`) Findings

- **Split entry points**: `index.html` mounts the full Classic workbench using synchronous `localStorage` (5 MiB quota, two bundled WAV fixtures), while `remote.html` (`/local-playlists.html` in local mode) is a minimal standalone list/create page with no track membership, editing, or playback.
- **Boundary check gap**: `scripts/check-package-boundaries.mjs` only validates `['userscript', 'tauri']` for app-level imports and skips `apps/web`.
- **Flat platform folder**: `apps/web/src/platform/` mixes workbench wiring, `localStorage`, remote playlist HTTP calls, and ownership preflight without a dedicated API client layer or runtime-mode resolution (`standalone` / `local-service` / `remote-service`).

### 2.2 Web Backend (`crates/am-web-service`) Findings

- **Single-threaded runtime + single-connection lock contention**: `src/main.rs` uses `#[tokio::main(flavor = "current_thread")]` and `src/http.rs` serializes every read and write behind one `Arc<Mutex<PlaylistStore>>` wrapping one `rusqlite::Connection`, returning `503 Busy` under contention.
- **Missing SQLite durability/concurrency pragmas and process lock**: `src/playlists.rs` omits `journal_mode = WAL`, `foreign_keys = ON`, `synchronous = NORMAL`, `temp_store = MEMORY`, `cache_size`, and an exclusive process lock file (unlike `resource_cache.rs`).
- **O(N) application-level duplicate name check**: `PlaylistStore::create` reads every playlist name for the owner and compares NFKC + lowercase strings in Rust, lacking a DB-enforced uniqueness index.
- **Coupled layers & non-extensible routing**: `playlists.rs` combines DTO deserialization, normalization, permission checks, transactions, and SQL. `http.rs` routes everything through a single `any(playlists_route)` handler, and `error.rs` hardcodes `Allow: GET, POST` for all `MethodNotAllowed` responses.
- **No schema migration framework**: `playlists.rs` only accepts `(APPLICATION_ID, 1)` with a single `playlists` table and cannot evolve cleanly to host tracks, ordered playlist memberships, favorites, history, custom recipes, or scoped namespaces.

### 2.3 Broader Rust Backend (`apps/tauri/src-tauri` & `crates/*`) Audit

| ID     | Location                                                          | Observed Issue                                                                                                                                                                                                                             | Action                                                                                                                                                                                                         |
| ------ | ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **B1** | `apps/tauri/src-tauri/src/storage/product.rs`                     | `save_product_data` and `load_product_data` are synchronous `#[tauri::command]` handlers doing up to 32 MiB disk I/O + `sync_all` on the caller thread (AppKit main thread on macOS), guarded by global `static PRODUCT_WRITE: Mutex<()>`. | **Fix in Stage 0**: Convert to `async` + `spawn_blocking` (matching `sidebar_collapse_preference` in the same file) and move the lock into `RuntimeState` with zero IPC or file-format change.                 |
| **B2** | `apps/tauri/src-tauri/src/state.rs` & `storage/resource_cache.rs` | Production paths call `.lock().unwrap()`, risking cascading panics if a mutex is poisoned; `RuntimeState` flattens 21 fields and 12 mutexes.                                                                                               | **Fix in Stage 0**: Add a unified lock helper to remove production `.unwrap()` calls; group internal state incrementally without altering public IPC contracts.                                                |
| **B3** | Duplicated SQLite setup                                           | `am-web-service`, `tauri/storage/plugins.rs`, and `tauri/storage/resource_cache.rs` each roll their own SQLite open, pragma, version check, and lock patterns.                                                                             | **Standardize in Stage 1**: Establish clean SQLite lifecycle + migration patterns in `am-web-service` first; extract a dependency-clean `crates/am-sqlite-kit` only when a second consumer actively adopts it. |
| **B4** | `apps/tauri/src-tauri/src/storage/plugins.rs`                     | Every `PluginStore::transaction` loads all 17 tables into memory and executes full-table `DELETE` + re-`INSERT` across all 17 tables on commit.                                                                                            | **Defer**: Touches native plugin authority and crash-recovery guarantees; keep isolated from Web delivery.                                                                                                     |
| **B5** | Large files in `apps/tauri/src-tauri/src/`                        | `douyin_browser/search.rs` (63 KB), `douyin_browser.rs` (61 KB), `plugins/executor.rs` (37 KB).                                                                                                                                            | **Defer**: Already-accepted platform/isolation drivers; avoid speculative splitting in this branch.                                                                                                            |

---

## 3. Target Architecture Split

### 3.1 Multi-Runtime Architecture Comparison

| Aspect             | Userscript (`apps/userscript`)                      | Tauri (`apps/tauri`)                                              | Web (`apps/web` + `crates/am-web-service`)                                                   |
| ------------------ | --------------------------------------------------- | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| Shared domain & UI | `core` + `music-workbench` + `ui` + `theme-default` | Same                                                              | **Same (unified Classic workbench)**                                                         |
| Authoritative data | `GM.*` generation storage                           | `product.json` + WebView mirror                                   | **Backend DB (SQLite WAL / PG-portable)**; `localStorage` fallback in standalone static mode |
| Backend model      | None                                                | In-process Rust IPC host (OS vault, CDP, proxies, plugin sandbox) | **Standalone HTTP service** (concurrent requests, stateless auth, multi-tenant isolation)    |
| Boundary rule      | No Tauri/Node/Web                                   | Composes native plugin crates                                     | Strictly isolated from `tauri`, `am-plugin-*`, `keyring` (`check-rust-workspace.mjs`)        |

### 3.2 Web Frontend Directory Layout (`apps/web/src/`)

Consolidate into one Classic entry supporting 3 detected modes: `standalone`, `local-service`, and `remote-service`:

```text
apps/web/src/
├── main.ts                          # Single entry (?preflight=ownership + workbench mount)
├── app/
│   ├── runtime-mode.ts              # Detect standalone / local-service / remote-service
│   └── mount-workbench.ts           # Pinia, styles, Classic root composition
├── api/                             # Pure TS HTTP clients (no Vue, unified AppError decoding)
│   ├── client.ts                    # fetch wrapper, Bearer header, AbortSignal, error mapping
│   ├── health.ts                    # /api/v1/health probe
│   ├── library.ts                   # /api/v1/library, tracks, favorites, history, recipes
│   └── playlists.ts                 # /api/v1/playlists CRUD & ordered track updates
├── platform/                        # WorkbenchRuntime port implementations
│   ├── configure-web-workbench.ts   # Wire ports, built-in themes, and test source
│   ├── web-storage.ts               # Standalone localStorage adapter
│   ├── server-storage-bridge.ts     # Server-authoritative hydrate + serialized async commit bridge
│   ├── session-store.ts             # In-memory token & capability state (never in localStorage)
│   ├── same-origin-media-http.ts    # Bounded same-origin media HTTP port
│   └── ownership-preflight.ts       # Read-only browser preflight
├── features/
│   ├── music-sources/               # Built-in test source & future bounded Web source adapter
│   ├── plugins/                     # Built-in theme directory
│   └── server-connection/           # Embedded server connection, token entry, one-time local import
└── styles/
    └── app.css
```

> Compatibility note: During transition, `remote.html` (and `/local-playlists.html`) can redirect or guide users into the unified Classic server view so existing bookmarks keep working.

### 3.3 Web Backend Directory Layout (`crates/am-web-service/src/`)

Four focused layers with one-way dependencies (`http -> service -> domain`, `repository -> domain`):

```text
crates/am-web-service/src/
├── main.rs                          # Thin CLI (--local / --preflight / server) + graceful shutdown
├── lib.rs                           # Public wiring entry points for integration tests
├── config.rs                        # Validated env config, paths, budgets, and safety checks
├── error.rs                         # Structured ServiceError -> AppErrorState JSON (no hardcoded Allow)
├── auth/
│   ├── mod.rs                       # Actor, granular Permission, IdentityMode (Bearer / Local)
│   └── jwt.rs                       # RS256 at+jwt verification & subject bindings
├── domain/                          # Pure domain types and validation (no HTTP/SQL dependencies)
│   ├── mod.rs
│   ├── normalization.rs             # NFKC, whitespace collapsing, UTF-16 length, normalized keys
│   ├── track.rs                     # Track / LibraryTrackRecord / CustomTrackAsset bounds
│   ├── playlist.rs                  # Playlist validation rules and limits
│   └── library.rs                   # Library snapshot projection and history trimming
├── repository/                      # Persistence traits + SQLite implementation (PG-ready boundary)
│   ├── mod.rs                       # Repository traits & typed conflict errors
│   ├── sqlite/
│   │   ├── mod.rs                   # Read pool + single-writer mutex, WAL pragmas, process lock
│   │   ├── migrations.rs            # schema_migrations table & forward migration runner
│   │   ├── sql/                     # Embedded SQL scripts (0001_v1_baseline.sql, 0002_library_v2.sql)
│   │   ├── user_repo.rs
│   │   ├── playlist_repo.rs
│   │   └── library_repo.rs
│   └── preflight.rs                 # Offline immutable preflight supporting v1 and v2 schemas
├── service/                         # Application use cases (authorization, transactions, optimistic locks)
│   ├── mod.rs
│   ├── playlist_service.rs
│   └── library_service.rs
└── http/                            # Axum transport layer (router, middleware, extractors, handlers)
    ├── mod.rs                       # Router assembly, security headers, body limits, timeouts
    ├── extractors.rs                # AuthenticatedActor & BoundedJson<T>
    ├── health.rs                    # GET /api/v1/health
    ├── playlists.rs                 # /api/v1/playlists & /api/v1/playlists/{id}/tracks
    ├── library.rs                   # /api/v1/library, /tracks, /favorites, /history, /namespaces
    └── static_files.rs              # --local static assets + Host/Sec-Fetch-Site checks
```

---

## 4. Backend Database Architecture

### 4.1 Engine Strategy and Portability (SQLite Default, PostgreSQL-Ready)

- **Default engine**: Embedded SQLite 3 (`rusqlite` bundled) for zero-ops local and self-hosted single-binary deployment.
- **Portability discipline** (so PostgreSQL can later be added under `repository/postgres/` with zero service/HTTP changes):
  1. **Trait boundary**: `service/` depends exclusively on repository traits, never `rusqlite` types.
  2. **Portable SQL rules**: Explicit string primary keys (no `rowid` business keys), Unix-ms `INTEGER` timestamps (`*_at_ms`), `INTEGER CHECK (col IN (0, 1))` booleans, standard `ON CONFLICT (...) DO UPDATE` (no `INSERT OR REPLACE` cascade hazards), and JSON columns restricted to low-cardinality embedded value objects rather than filter/join keys.
  3. **Forward-only versioned migrations**: Preserve `PRAGMA application_id = 0x414d5750`, track applied steps in `schema_migrations (version, name, checksum, applied_at_ms)` alongside `user_version`, and run idempotently inside `BEGIN IMMEDIATE`.

### 4.2 Concurrency and Performance Model

1. **Multi-threaded Tokio runtime**: Replace `flavor = "current_thread"` in `main.rs` with standard multi-threaded Tokio.
2. **WAL Read/Write Split**:
   - Pragmas: `journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = ON`, `busy_timeout = 5000`, `temp_store = MEMORY`, `cache_size = -8192`.
   - **Read pool**: 2–4 `SQLITE_OPEN_READ_ONLY` connections allowing concurrent `GET` traffic without write-lock stalls.
   - **Single writer**: Dedicated write connection guarded by `tokio::sync::Mutex` using `BEGIN IMMEDIATE`; all validation, normalization, and JSON decoding happen before acquiring the write lock.
3. **Process lock & clean shutdown**:
   - Acquire an exclusive `<db>.lock` file lock at startup to prevent accidental multi-process corruption.
   - On `SIGINT`/`SIGTERM`, close readers and run `PRAGMA wal_checkpoint(TRUNCATE)` on the writer so normal shutdown leaves no lingering `-wal`/`-shm` sidecars for offline `--preflight`.

### 4.3 Core Schema (v2)

Strictly enforces Any Music's ownership contract: persist only stable track identities, playlist structure, published custom recipes, and necessary operation metadata—never ephemeral stream URLs, Blob URLs, media bytes, or source credentials.

| Table                    | Primary Key                         | Key Columns & Constraints                                                                                                                                                                                                                                                                                                                   | Indexes & Rationale                                                                                                                                                         |
| ------------------------ | ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `schema_migrations`      | `version`                           | `name`, `checksum`, `applied_at_ms`                                                                                                                                                                                                                                                                                                         | Forward migration audit trail                                                                                                                                               |
| `users`                  | `id`                                | `display_name`, `library_revision`, `history_limit CHECK(1..=500)`, `created_at_ms`, `updated_at_ms`, `deleted_at_ms`                                                                                                                                                                                                                       | Tenant isolation root; `deleted_at_ms` retires deleted IDs; `library_revision` powers ETag/optimistic concurrency                                                           |
| `user_identity_bindings` | `(issuer, subject)`                 | `user_id FK->users(id)`, `permissions_json`, `revoked_at_ms`, `created_at_ms`                                                                                                                                                                                                                                                               | Decouples external IdP subjects from local user identities                                                                                                                  |
| `tracks`                 | `(owner_id, track_id)`              | `plugin_id`, `media_kind CHECK('video','audio','custom')`, `resource_id`, `part_id`, `page_url`, `title`, `custom_name`, `artwork_url`, `duration_ms`, `source_duration_ms`, `published_at_ms`, `description`, `artists_json`, `source_tags_json`, `statistics_json`, `acquisition_json`, `favorited_at_ms`, `added_at_ms`, `updated_at_ms` | Partial index `idx_tracks_owner_fav (owner_id, favorited_at_ms DESC) WHERE favorited_at_ms IS NOT NULL` for fast favorites; `idx_tracks_owner_updated` for library ordering |
| `playlists`              | `(owner_id, id)`                    | `sort_order`, `name`, `name_normalized`, `description`, `cover_ref`, `revision`, `created_at_ms`, `updated_at_ms`                                                                                                                                                                                                                           | `UNIQUE(owner_id, name_normalized)` replaces O(N) full-table duplicate scanning with O(log N) DB-enforced uniqueness; `revision` guards concurrent edits                    |
| `playlist_tracks`        | `(owner_id, playlist_id, track_id)` | `position`, `added_at_ms`, **composite FKs** `(owner_id, playlist_id)` and `(owner_id, track_id)` `ON DELETE CASCADE`                                                                                                                                                                                                                       | Composite tenant-scoped FKs enforce **zero cross-tenant references and zero dangling track IDs** at the DB layer; indexed by `(owner_id, playlist_id, position)`            |
| `custom_tracks`          | `(owner_id, track_id)`              | `version`, `recipe_json`, `creator_json`, `source_credits_json`, `created_at_ms`, composite FK `-> tracks ON DELETE CASCADE`                                                                                                                                                                                                                | Maps `PublishedCustomTrackAsset`; excludes runtime `compiledSegments` cache                                                                                                 |
| `playback_history`       | `(owner_id, track_id)`              | `entry_id`, `started_at_ms`, `updated_at_ms`, `position_ms`, `duration_ms`, `completed CHECK(0,1)`, `completed_at_ms`, `play_count`, `custom_track_version`, composite FK `-> tracks ON DELETE CASCADE`                                                                                                                                     | `idx_history_owner_recent (owner_id, updated_at_ms DESC)` for fast list & `history_limit` pruning                                                                           |
| `user_kv_namespaces`     | `(owner_id, namespace, key)`        | `value_json`, `revision`, `updated_at_ms`, FK `-> users(id)`                                                                                                                                                                                                                                                                                | Isolates plugin/shell/queue namespaces (`shell`, `playback-queue`, `plugin:feature.tags`, `plugin:feature.composer`) from core library tables                               |

### 4.4 Lossless v1 → v2 Migration

When opening a v1 database (`application_id = 0x414d5750`, `user_version = 1`), the migration runner executes inside one `BEGIN IMMEDIATE` transaction: seed `users` from distinct `playlists.owner` rows, create v2 tables/indexes, compute `name_normalized` in Rust for every v1 row (failing closed without data loss on any corrupt duplicate), copy rows, swap tables, record `schema_migrations`, and bump `user_version = 2`. Offline `--preflight` supports inspecting both v1 and v2 databases.

---

## 5. Phased Implementation Plan and Acceptance Criteria

### Stage 0: Low-Risk Existing Hygiene and Boundary Guards

- **Goal**: Clean up known foundational issues and guardrails before building new Web features.
- **Work**:
  1. Add `web` to app-level checks in `scripts/check-package-boundaries.mjs`.
  2. Remove hardcoded `Allow: GET, POST` from `crates/am-web-service/src/error.rs` and carry allowed methods per route.
  3. Apply low-risk Tauri backend cleanups (B1, B2): convert `apps/tauri/src-tauri/src/storage/product.rs` (`load_product_data` / `save_product_data`) to `async` + `spawn_blocking`, move its lock into `RuntimeState`, and replace production `.lock().unwrap()` calls in `state.rs` with a unified lock error helper.
- **Exit criteria**: `pnpm lint`, `pnpm test`, `cargo test --workspace --locked`, and `pnpm check:native` pass with zero behavior regression.

### Stage 1: `am-web-service` Layered Refactor & Schema v2 Migration Engine

- **Goal**: Establish the layered backend architecture, SQLite WAL read/write pool, exclusive process lock, forward migrations, and `/api/v1/health` while staying 100% compatible with existing `/api/v1/playlists`.
- **Work**:
  1. Split `am-web-service` into `config`, `auth`, `domain`, `repository`, `service`, and `http`.
  2. Switch `main.rs` to multi-threaded Tokio, add `<db>.lock` exclusive lock, and run `PRAGMA wal_checkpoint(TRUNCATE)` on graceful shutdown.
  3. Implement WAL read pool + single-writer channel, `schema_migrations`, and v1 → v2 lossless migration with all v2 tables and indexes.
  4. Update `preflight.rs` for v1/v2 inspection and expose `GET /api/v1/health`.
- **Exit criteria**: Existing `playlists` and `preflight` integration tests pass; new tests prove fresh v2 bootstrap, v1 → v2 lossless upgrade, DB-level unique name enforcement, concurrent read/write stability, and clean WAL checkpoint on shutdown.

### Stage 2: Complete Library REST API & Permissions

- **Goal**: Deliver the full server-authoritative API required by the Classic workbench.
- **Work**:
  1. Extend `Permission` while remaining backward compatible (`playlists:read`, `playlists:create`, plus `playlists:write`, `library:read`, `library:write`; `--local` grants full local permissions).
  2. Implement bounded JSON endpoints with `Cache-Control: no-store` and `AppErrorState` errors:
     - `GET /api/v1/library` (full stable library snapshot + `revision` + `ETag` / `If-None-Match`).
     - `GET/POST /api/v1/playlists`, `PATCH/DELETE /api/v1/playlists/{id}`, `PUT /api/v1/playlists/{id}/tracks` (optimistic `expectedRevision`).
     - `PUT/DELETE /api/v1/library/tracks/{trackId}`, `POST /api/v1/library/import` (one-time local import), `PUT /api/v1/library/history/{trackId}`, `PATCH /api/v1/library/settings`.
     - `GET/PUT/DELETE /api/v1/namespaces/{namespace}/{key}`.
- **Exit criteria**: Integration tests verify strict cross-user isolation, optimistic lock conflict handling, payload/quota enforcement, and full restart persistence.

### Stage 3: `apps/web` Consolidation & Unified Classic Workbench Server Integration

- **Goal**: Run the full Classic workbench directly against the backend in `--local` and remote modes.
- **Work**:
  1. Reorganize `apps/web/src/` into `app/`, `api/`, `platform/`, and `features/`, with `/api/v1/health`-based runtime mode detection (`standalone` / `local-service` / `remote-service`).
  2. Implement `server-storage-bridge.ts`: hydrate authoritative library before mount and serialize mutations to backend endpoints, surfacing conflicts/errors through standard `AppError`.
  3. Add lightweight server connection controls (in-memory Bearer token + disconnect cancellation) and one-time import for existing `any-music:web:local-library:v1` browser data.
  4. Point `--local` root `/` to unified `/index.html`, keeping `/remote.html` and `/local-playlists.html` as compatibility redirects/guides.
- **Exit criteria**: `pnpm --filter @any-music/web test`, `typecheck`, and `build:web` pass; tests cover standalone fallback, local-service persistence across reload/restart, remote Bearer lifecycle, and error recovery.

### Stage 4: Web Media Playback, Cover Storage & Bounded Source Contract

- **Goal**: Close the loop on playback, custom recipes, playlist covers, and future source extensibility without falling into anti-bot traps.
- **Work**:
  1. Verify same-origin test tracks and `audio-composition` custom recipes end-to-end against server-stored library records (playback, seek, cancel, export).
  2. Add bounded, owner-scoped server cover upload/read endpoints (MIME & byte limits, stable `coverRef`, no raw paths).
  3. Define a clean, bounded read-only server source gateway port contract for future incremental source additions without coupling them to this delivery.
- **Exit criteria**: Automated tests cover playback resolution, custom recipe round-trip, and owner-scoped cover upload/read/delete.

### Stage 5: Deployment Verification, Docs Sync & Root Quality Gates

- **Goal**: Validate deployment smoke checks, update canonical docs, and pass all root pre-commit gates.
- **Work**:
  1. Update `apps/web/scripts/check-https-deployment.mjs` to exercise health, v2 library endpoints, and restart recovery.
  2. Update `docs/en/modules/web.md`, `docs/zh-cn/板块/Web工作台.md`, `docs/en/modules/web-host-ownership.md`, `docs/zh-cn/板块/Web宿主数据归属.md`, and local `AGENTS.md` files.
  3. Run full root checks (`check:privacy`, `check:privacy:history`, `test`, `typecheck`, `lint`, `format:check`, `build`, `check:native`, `check:rust:boundaries`, `check:rust:msrv`, `check:rust:deny`, `check:web:deployment`).
  4. Move the record to `acceptance/` once implementation is ready (live browser verification only on explicit user request).

---

## 6. Three Key Decisions to Confirm Before Coding

1. **Entry consolidation**: Confirm switching `--local` `/` directly to the unified Classic workbench backed by SQLite, while turning `/remote.html` and `/local-playlists.html` into compatibility redirects/guides.
2. **Broader Tauri cleanup scope**: Confirm doing low-risk Stage 0 Tauri cleanups (`storage/product.rs` async + `RuntimeState` lock, removing production `.lock().unwrap()` in `state.rs`) in this branch while deferring `plugins.rs` 17-table diff writes and `douyin_browser` file splitting to a dedicated follow-up.
3. **Web source scope**: Confirm completing full library + same-origin test source + custom recipes + covers first without blocking on third-party anti-bot/account proxying.
